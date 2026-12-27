//! The Paper view on screen: keeps each document's copy up to date on a background job, shows the pages' own layout while a
//! tool works on it, and saves a copy as a file. How the pages are set is in the reading profiles (`crate::reading`).

use std::sync::Arc;

use craft::host::queue::{JobQueue, Priority, QueueCounts};
use craft::host::{Host, PickRequest, Wake};
use myapp_engine::paper::{Paper, PaperChange, PaperCopy, PaperDone};
use myapp_engine::{DocId, Document};
use myapp_render::DocInfo;

use crate::{Mode, MyAppApp, QuickTool, canvas};

/// A copy made as a file: its bytes, and the typefaces it could not have.
type Made = Result<(Vec<u8>, Vec<String>), String>;

/// The jobs that set pages.
pub(crate) struct PaperJobs {
    jobs: JobQueue<DocId, PaperDone>,
    file_jobs: JobQueue<(), Made>,
    /// Where the copy being made as a file goes.
    file_to: Option<std::path::PathBuf>,
    /// The document and look whose kept pages were told of.
    told: Option<(DocId, Arc<Paper>)>,
}

impl PaperJobs {
    pub(crate) fn new(host: &Host, wake: &Wake) -> Self {
        PaperJobs {
            jobs: crate::app::queue(host, wake, "myapp-paper"),
            file_jobs: crate::app::queue(host, wake, "myapp-paper-file"),
            file_to: None,
            told: None,
        }
    }
}

impl PaperJobs {
    /// Whether pages are being set, or a copy written.
    pub(crate) fn pending(&self) -> bool {
        self.jobs.counts() != QueueCounts::default() || self.file_jobs.counts() != QueueCounts::default()
    }
}

/// Whether `tool` reads the pages or marks their words: those it can do on pages set again. The others work on the pages' own
/// layout, which shows while they are chosen.
fn reads(tool: QuickTool) -> bool {
    match tool {
        QuickTool::Select | QuickTool::Hand | QuickTool::Cite | QuickTool::ColumnSelect | QuickTool::MarqueeZoom | QuickTool::Snapshot => true,
        QuickTool::Comment(tool) => tool.markup().is_some(),
        _ => false,
    }
}

impl MyAppApp {
    /// Brings the Paper views up to date; called once a frame.
    pub(crate) fn poll_paper(&mut self) {
        while let Some(done) = self.paper.jobs.try_recv() {
            let id = done.key;
            match self.session.finish_paper(id, done.result) {
                PaperChange::Nothing => {}
                PaperChange::Drawing => {
                    for view in self.views.iter_mut().filter(|v| v.id == id) {
                        view.redraw_pages();
                    }
                }
                PaperChange::Words => {
                    for view in self.views.iter_mut().filter(|v| v.id == id) {
                        view.invalidate_content();
                    }
                }
                PaperChange::Failed(why) => {
                    self.notify_fmt("The pages couldn't be set again: {e}", &[("e", &why)]);
                    // The colours stay; the text is left as the document has it.
                    self.session.set_paper(id, None);
                }
            }
            self.tell_of_kept_pages(id);
        }
        self.finish_paper_file();
        let Some((index, id)) = self.active_ids() else { return };
        let works = !reads(self.quick_tool)
            || self.mode == Mode::Edit
            || crate::side_panels::panel_visible(self, crate::LeftPanel::Tool("edit"))
            || self.moved_drawing_picked(index, id);
        if self.session.pause_paper(id, works) {
            for view in self.views.iter_mut().filter(|v| v.id == id) {
                view.invalidate_content();
            }
        }
        if self.paper.jobs.contains(&id) {
            return;
        }
        let Some(doc) = self.session.get(id) else { return };
        let Some(job) = doc.paper_job() else { return };
        // The pages being read come first; the whole book follows.
        let first = doc.paper().is_none() && !works;
        let job =
            if first && doc.info.pages.len() > 12 && !doc.paper_started() { job.near(self.views.get(index).map_or(0, |v| v.current())) } else { job };
        self.paper.jobs.submit(id, Priority::VISIBLE, move |cancel| job.run(&|| cancel.is_cancelled()));
    }

    /// Whether a drawing is chosen on a page whose places moved: it is changed where the book has it.
    fn moved_drawing_picked(&self, index: usize, id: DocId) -> bool {
        let (Some(view), Some(doc)) = (self.views.get(index), self.session.get(id)) else { return false };
        let marks = ["Highlight", "Underline", "StrikeOut", "Squiggly"];
        let drawing = |(page, at): &(usize, usize)| {
            let own = doc.info.annotations.iter().filter(|a| a.page == *page && a.index == *at);
            own.into_iter().any(|a| !marks.contains(&a.subtype.as_str())) && doc.paper_moves(*page)
        };
        view.session.comments.selection().iter().any(drawing)
    }

    /// Says once for each look how many pages keep their own type.
    fn tell_of_kept_pages(&mut self, id: DocId) {
        let Some(doc) = self.session.get(id) else { return };
        let (Some(copy), Some(paper)) = (doc.paper().filter(|c| !c.partial()), doc.paper_wanted().cloned()) else { return };
        if self.paper.told.as_ref().is_some_and(|(d, p)| *d == id && *p == paper) {
            return;
        }
        let kept = copy.kept();
        let missing = copy.missing().join(", ");
        self.paper.told = Some((id, paper));
        if !missing.is_empty() {
            self.notify_fmt("This computer can't set pages in {fonts}; Inter is used instead", &[("fonts", &missing)]);
        }
        if kept > 0 {
            self.notify_fmt("{n} pages keep the book's own type, in the new colours: formulas, or text over drawings", &[("n", &kept.to_string())]);
        }
    }

    /// File ▸ Save a Paper copy: the active document as a PDF of its own, set as it shows.
    pub(crate) fn save_paper_copy(&mut self) {
        let Some((_, id)) = self.active_ids() else { return };
        let Some(doc) = self.session.get(id) else { return };
        if doc.paper_wanted().is_none() {
            self.notify_tr("Choose a Paper template that sets the text first");
            return;
        }
        if let Err(why) = doc.check_copying() {
            self.notify_error(why);
            return;
        }
        let stem = Self::file_stem(&doc.name);
        let request = PickRequest::save("paper").file_name(format!("{stem} (Paper).pdf")).filter("PDF", &["pdf"]);
        self.pick_first(request, None, move |app, _, path| app.write_paper_copy(id, path));
    }

    fn write_paper_copy(&mut self, id: DocId, path: std::path::PathBuf) {
        let Some(doc) = self.session.get(id) else { return };
        let Some(paper) = doc.paper_wanted() else { return };
        // The copy never takes the document's own place.
        if doc.path.as_deref().is_some_and(|p| std::path::Path::new(p) == path) {
            self.notify_tr("Choose another name: the copy can't replace the book");
            return;
        }
        let job = doc.paper_file(Paper::clone(paper));
        self.paper.file_to = Some(path);
        self.paper.file_jobs.submit((), Priority::VISIBLE, move |cancel| job.file(&|| cancel.is_cancelled()));
        self.notify_tr("Making the copy…");
    }

    fn finish_paper_file(&mut self) {
        while let Some(done) = self.paper.file_jobs.try_recv() {
            let Some(path) = self.paper.file_to.take() else { continue };
            let written = done.result.and_then(|(bytes, replaced)| {
                craft::atomic::atomic_write(&path, &bytes).map_err(|e| e.to_string())?;
                Ok(replaced)
            });
            match written {
                Ok(replaced) => {
                    self.notify_fmt("Exported to {path}", &[("path", &path.display().to_string())]);
                    if !replaced.is_empty() {
                        self.notify_tr("The copy uses Inter: the licence of the typeface chosen doesn't let it go into a file");
                    }
                }
                Err(e) => self.notify_fmt("Couldn't write {name}: {e}", &[("name", &path.display().to_string()), ("e", &e)]),
            }
        }
    }
}

/// What a view knows of the copy it shows.
pub(crate) struct ShownCopy {
    copy: Arc<PaperCopy>,
    generation: u64,
    info: Arc<DocInfo>,
}

impl canvas::DocView {
    /// Lays the pages out in the sizes `info` gives them: larger text can make them larger.
    fn take_sizes(&mut self, info: &DocInfo) {
        self.page_sizes = info.pages.iter().map(|p| (p.width, p.height)).collect();
    }

    /// The document's links and comments where they show, while the pages are set again; `None` when the document's own
    /// places hold.
    pub(crate) fn shown_info(&mut self, doc: &Document) -> Option<Arc<DocInfo>> {
        let copy = doc.paper();
        self.session.paper = copy.cloned();
        let Some(copy) = copy else {
            if self.shown_copy.take().is_some() {
                self.take_sizes(&doc.info);
            }
            return None;
        };
        let generation = doc.edit_generation();
        if let Some(shown) = self.shown_copy.as_ref().filter(|s| s.generation == generation && Arc::ptr_eq(&s.copy, copy)) {
            return Some(Arc::clone(&shown.info));
        }
        let info = Arc::new(copy.info(&doc.info));
        self.take_sizes(&info);
        self.shown_copy = Some(ShownCopy { copy: Arc::clone(copy), generation, info: Arc::clone(&info) });
        Some(info)
    }
}
