use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::Result;
use ignore::{WalkBuilder, WalkState};
use indicatif::{ProgressBar, ProgressStyle};
use rayon::prelude::*;

use crate::config::Config;
use crate::output::Output;
use crate::tasks::Task;

const PB_TEMPLATE: &str = "   {prefix:.cyan.bold} [{bar:35}] {pos}/{len} files";

/// Packages a world into an [`Output`] according to a [`Config`].
pub struct Packager<O: Output> {
    pub(crate) config: Config,
    pub(crate) world: PathBuf,
    pub(crate) output: O,
    pub(crate) progress: ProgressBar,
    /// Whether the world uses the 26.1+ layout (`dimensions/<namespace>/<name>/...`)
    pub(crate) modern_layout: bool,
}

impl<O: Output> Packager<O> {
    pub fn new(config: Config, world: PathBuf, output: O) -> Self {
        let modern_layout = world.join("dimensions").is_dir();

        Self { config, world, output, progress: ProgressBar::hidden(), modern_layout }
    }

    /// Show a progress bar on stderr while packaging.
    pub fn with_progress(mut self) -> Self {
        let style = ProgressStyle::with_template(PB_TEMPLATE).unwrap().progress_chars("=>-");
        self.progress = ProgressBar::new(0).with_style(style).with_prefix("Progress");
        self
    }

    /// Package the world. Errors on individual files are logged as warnings
    /// and do not stop the packaging.
    pub fn run(self) -> Result<()> {
        let mut tasks = self.world_tasks()?;
        tasks.extend(self.extra_tasks());

        self.progress.set_length(tasks.len() as u64);
        tasks.par_iter().for_each(|task| {
            self.run_task(task).unwrap_or_else(|err| self.progress.suspend(|| {
                log::warn!("{err:#} [{}]", task.path().display())
            }));
            self.progress.inc(1);
        });
        self.progress.finish_and_clear();

        self.output.finish()
    }

    fn extra_tasks(&self) -> Vec<Task> {
        let mut tasks = vec![];
        tasks.extend(self.config.extra_entries.iter().cloned().map(Task::Extra));
        tasks.extend(self.config.resourcepack.clone().map(Task::Resourcepack));

        tasks
    }

    fn world_tasks(&self) -> Result<Vec<Task>> {
        let tasks = Mutex::new(vec![]);
        let walker = WalkBuilder::new(&self.world)
            .git_ignore(false)
            .overrides(self.config.accepted_entries(&self.world)?)
            .same_file_system(true)
            .build_parallel();

        walker.run(|| Box::new(|result| {
            match result.ok().and_then(|e| Task::detect(&self.world, e.path())) {
                None => WalkState::Continue,
                Some(task) => {
                    tasks.lock().unwrap().push(task);
                    WalkState::Skip
                },
            }
        }));

        Ok(tasks.into_inner().unwrap())
    }
}
