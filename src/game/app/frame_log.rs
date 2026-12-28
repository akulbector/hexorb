//! Per-frame timing log for real-window pacing diagnostics (`--frame-log FILE`).

use std::io::Write;
use std::path::PathBuf;

pub(super) const SLOW_MS: f32 = 20.0;

#[derive(Clone, Copy, Default, Debug)]
pub(super) struct FrameSample {
    pub(super) frame: u32,
    pub(super) steps: u32,
    pub(super) total_ms: f32,
    pub(super) work_ms: f32,
    pub(super) gap_ms: f32,
    pub(super) sim_ms: f32,
    pub(super) mesh_ms: f32,
    pub(super) prep_ms: f32,
    pub(super) acquire_ms: f32,
    pub(super) encode_ms: f32,
    pub(super) submit_ms: f32,
    pub(super) present_ms: f32,
    pub(super) poll_ms: f32,
}

impl FrameSample {
    /// Name of the stage that took the most time in this frame.
    pub(super) fn slowest_stage(&self) -> &'static str {
        let stages = [
            ("gap", self.gap_ms),
            ("sim", self.sim_ms),
            ("mesh", self.mesh_ms),
            ("prep", self.prep_ms),
            ("acquire", self.acquire_ms),
            ("encode", self.encode_ms),
            ("submit", self.submit_ms),
            ("present", self.present_ms),
            ("poll", self.poll_ms),
        ];
        stages.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or("unknown", |(n, _)| n)
    }
}

#[derive(Debug, Default)]
pub(super) struct FrameSummary {
    pub(super) count: usize,
    pub(super) median_ms: f32,
    pub(super) p95_ms: f32,
    pub(super) p99_ms: f32,
    pub(super) worst_ms: f32,
    pub(super) slow_count: usize,
    pub(super) slow_stages: Vec<(&'static str, usize)>,
}

impl FrameSummary {
    pub(super) fn from_samples(samples: &[FrameSample]) -> Self {
        if samples.is_empty() {
            return Self::default();
        }
        let mut totals: Vec<f32> = samples.iter().map(|s| s.total_ms).collect();
        totals.sort_by(|a, b| a.total_cmp(b));
        let pct = |p: f32| -> f32 {
            let idx = (((totals.len() - 1) as f32) * p).round() as usize;
            totals[idx.min(totals.len() - 1)]
        };
        let mut slow_count = 0usize;
        let mut stage_counts: [(&'static str, usize); 9] = [
            ("gap", 0),
            ("sim", 0),
            ("mesh", 0),
            ("prep", 0),
            ("acquire", 0),
            ("encode", 0),
            ("submit", 0),
            ("present", 0),
            ("poll", 0),
        ];
        for s in samples {
            if s.total_ms > SLOW_MS {
                slow_count += 1;
                let top = s.slowest_stage();
                if let Some(entry) = stage_counts.iter_mut().find(|(n, _)| *n == top) {
                    entry.1 += 1;
                }
            }
        }
        let mut slow_stages: Vec<(&'static str, usize)> = stage_counts.into_iter().filter(|&(_, c)| c > 0).collect();
        slow_stages.sort_by_key(|stage| std::cmp::Reverse(stage.1));
        FrameSummary {
            count: samples.len(),
            median_ms: pct(0.50),
            p95_ms: pct(0.95),
            p99_ms: pct(0.99),
            worst_ms: *totals.last().unwrap_or(&0.0),
            slow_count,
            slow_stages,
        }
    }

    pub(super) fn format_line(&self) -> String {
        if self.count == 0 {
            return "frame-log: 0 frames recorded".into();
        }
        let stages = if self.slow_stages.is_empty() {
            "none".into()
        } else {
            self.slow_stages.iter().map(|(n, c)| format!("{n}={c}")).collect::<Vec<_>>().join(", ")
        };
        format!(
            "frame-log: {} frames | median {:.2} ms | p95 {:.2} ms | p99 {:.2} ms | worst {:.2} ms | >{:.0}ms: {} ({})",
            self.count, self.median_ms, self.p95_ms, self.p99_ms, self.worst_ms, SLOW_MS, self.slow_count, stages
        )
    }
}

pub(super) struct FrameLog {
    path: PathBuf,
    samples: Vec<FrameSample>,
    flushed: bool,
}

impl FrameLog {
    pub(super) fn new(path: PathBuf) -> Self {
        FrameLog { path, samples: Vec::with_capacity(8192), flushed: false }
    }

    pub(super) fn push(&mut self, sample: FrameSample) {
        self.samples.push(sample);
    }

    pub(super) fn finish(&mut self) {
        if self.flushed {
            return;
        }
        self.flushed = true;
        let summary = FrameSummary::from_samples(&self.samples);
        let line = summary.format_line();
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        match std::fs::File::create(&self.path) {
            Ok(file) => {
                let mut w = std::io::BufWriter::new(file);
                let _ = writeln!(w, "frame,steps,total_ms,work_ms,gap_ms,sim_ms,mesh_ms,prep_ms,acquire_ms,encode_ms,submit_ms,present_ms,poll_ms");
                for s in &self.samples {
                    let _ = writeln!(
                        w,
                        "{},{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3}",
                        s.frame, s.steps, s.total_ms, s.work_ms, s.gap_ms, s.sim_ms, s.mesh_ms, s.prep_ms,
                        s.acquire_ms, s.encode_ms, s.submit_ms, s.present_ms, s.poll_ms
                    );
                }
                let _ = writeln!(w, "# {line}");
                let _ = w.flush();
            }
            Err(e) => eprintln!("frame-log: could not write {}: {e}", self.path.display()),
        }
        println!("{line}");
    }
}

impl Drop for FrameLog {
    fn drop(&mut self) {
        self.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_reports_percentiles_and_slow_stage_counts() {
        let mut samples = Vec::new();
        for i in 0..100 {
            let mut s = FrameSample { frame: i, steps: 1, total_ms: 16.5, work_ms: 16.4, gap_ms: 0.1, acquire_ms: 14.0, encode_ms: 1.5, ..Default::default() };
            if i == 96 || i == 97 {
                s.total_ms = 33.2;
                s.acquire_ms = 30.1;
            } else if i == 98 {
                s.total_ms = 24.5;
                s.mesh_ms = 18.0;
                s.acquire_ms = 4.0;
            } else if i == 99 {
                s.total_ms = 34.0;
                s.gap_ms = 25.0;
                s.acquire_ms = 7.0;
            }
            samples.push(s);
        }
        let sum = FrameSummary::from_samples(&samples);
        assert_eq!(sum.count, 100);
        assert!((sum.median_ms - 16.5).abs() < 0.01);
        assert!((sum.worst_ms - 34.0).abs() < 0.01);
        assert_eq!(sum.slow_count, 4);
        assert_eq!(sum.slow_stages[0], ("acquire", 2));
        let line = sum.format_line();
        assert!(line.contains("acquire=2"));
        assert!(line.contains("mesh=1"));
        assert!(line.contains("gap=1"));
    }

    #[test]
    fn frame_log_writes_csv_and_summary_on_finish() {
        let path = std::env::temp_dir().join(format!("hexorb-frame-log-{}.csv", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let mut log = FrameLog::new(path.clone());
            log.push(FrameSample { frame: 0, steps: 1, total_ms: 16.6, work_ms: 16.5, gap_ms: 0.1, sim_ms: 0.5, mesh_ms: 0.2, prep_ms: 0.3, acquire_ms: 14.0, encode_ms: 1.0, submit_ms: 0.3, present_ms: 0.2, poll_ms: 0.0 });
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("frame,steps,total_ms,"));
        assert!(text.contains("0,1,16.600,"));
        assert!(text.contains("# frame-log: 1 frames"));
        let _ = std::fs::remove_file(&path);
    }
}
