// SPDX-License-Identifier: MPL-2.0
//! Read-only process checks for the session list's existing 500 ms refresh.
//! No subprocesses, CPU sampling, terminal input or history reads are needed.

pub(crate) fn has_work(
    pid: Option<u32>,
    foreground: Option<i32>,
    shell_name: &str,
    remote: bool,
    command_running: bool,
) -> bool {
    let Some(pid) = pid
        .and_then(|pid| i32::try_from(pid).ok())
        .filter(|pid| *pid > 0)
    else {
        return false;
    };
    let foreground_job = foreground.is_some_and(|group| group > 0 && group != pid);

    #[cfg(target_os = "macos")]
    {
        let Some(root) = process_info(pid) else {
            // A disappearing process is idle. If inspection is unavailable for
            // a live child, retain the shell/PTY signals instead.
            return unsafe { libc::kill(pid, 0) == 0 }
                && (remote || command_running || foreground_job);
        };
        if root.pbi_status == libc::SZOMB {
            return false;
        }
        if remote || command_running || foreground_job {
            return true;
        }
        // `exec agent` replaces the shell without changing its PID/group.
        let name = root
            .pbi_comm
            .iter()
            .take_while(|c| **c != 0)
            .map(|c| *c as u8);
        if !name.eq(shell_name.bytes().take(root.pbi_comm.len())) {
            return true;
        }

        // Background and suspended jobs still matter even at an idle prompt.
        // libproc returns a PID count here (unlike proc_listpids' byte count).
        let mut children = [0_i32; 128];
        let count = unsafe {
            libc::proc_listchildpids(
                pid,
                children.as_mut_ptr().cast(),
                std::mem::size_of_val(&children) as i32,
            )
        };
        let count = usize::try_from(count).unwrap_or(0).min(children.len());
        children[..count].iter().any(|child| {
            process_info(*child)
                .is_some_and(|info| info.pbi_ppid == pid as u32 && info.pbi_status != libc::SZOMB)
        }) || count == children.len()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = shell_name;
        remote || command_running || foreground_job
    }
}

#[cfg(target_os = "macos")]
fn process_info(pid: i32) -> Option<libc::proc_bsdinfo> {
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    let read = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    (read == size).then(|| unsafe { info.assume_init() })
}

/// Bind a resume report to a live, same-user process in this PTY's tree.
/// Birth time prevents a recycled PID from inheriting a previous report.
pub(crate) fn resume_owner(pid: u32, root: Option<u32>, _program: &str) -> Option<(u64, u64)> {
    #[cfg(target_os = "macos")]
    {
        let root = root?;
        let owner = process_info(i32::try_from(pid).ok()?)?;
        let shell = process_info(i32::try_from(root).ok()?)?;
        let uid = unsafe { libc::geteuid() };
        if uid == 0
            || owner.pbi_uid != uid
            || owner.pbi_status == libc::SZOMB
            || owner.e_tdev != shell.e_tdev
            || owner.e_tdev == u32::MAX
        {
            return None;
        }
        let mut current = pid;
        for _ in 0..64 {
            if current == root {
                return Some((owner.pbi_start_tvsec, owner.pbi_start_tvusec));
            }
            let info = process_info(i32::try_from(current).ok()?)?;
            if info.pbi_uid != uid || info.pbi_ppid == current || info.pbi_ppid <= 1 {
                return None;
            }
            current = info.pbi_ppid;
        }
        None
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (pid, root);
        None
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
    use std::{
        io::{Read, Write},
        sync::mpsc,
        time::{Duration, Instant},
    };

    struct Shell {
        child: Box<dyn portable_pty::Child + Send + Sync>,
        master: Box<dyn MasterPty + Send>,
        writer: Box<dyn Write + Send>,
        output: mpsc::Receiver<Vec<u8>>,
        _directory: tempfile::TempDir,
    }

    impl Shell {
        fn new() -> Self {
            let directory = tempfile::tempdir().unwrap();
            let pair = native_pty_system()
                .openpty(PtySize {
                    rows: 24,
                    cols: 80,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .unwrap();
            let mut command = CommandBuilder::new("/bin/zsh");
            command.args(["-d", "-f", "-i"]);
            command.env("ZDOTDIR", directory.path());
            command.env("PS1", "NIA_READY> ");
            command.env("RPROMPT", "");
            let child = pair.slave.spawn_command(command).unwrap();
            let writer = pair.master.take_writer().unwrap();
            let mut reader = pair.master.try_clone_reader().unwrap();
            let (send, output) = mpsc::channel();
            std::thread::spawn(move || {
                let mut bytes = [0; 4096];
                while let Ok(count) = reader.read(&mut bytes) {
                    if count == 0 || send.send(bytes[..count].to_vec()).is_err() {
                        break;
                    }
                }
            });
            let shell = Self {
                child,
                master: pair.master,
                writer,
                output,
                _directory: directory,
            };
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut text = Vec::new();
            while !String::from_utf8_lossy(&text).contains("NIA_READY> ") {
                text.extend(
                    shell
                        .output
                        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .unwrap(),
                );
            }
            shell.wait_activity(false);
            shell
        }

        fn active(&self) -> bool {
            has_work(
                self.child.process_id(),
                self.master.process_group_leader(),
                "zsh",
                false,
                false,
            )
        }

        fn send(&mut self, command: &[u8]) {
            self.writer.write_all(command).unwrap();
        }

        fn wait_activity(&self, expected: bool) {
            let deadline = Instant::now() + Duration::from_secs(5);
            while self.active() != expected {
                assert!(Instant::now() < deadline, "expected activity={expected}");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    impl Drop for Shell {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    #[test]
    fn silent_foreground_jobs_and_interrupts_do_not_affect_another_tab() {
        let mut working = Shell::new();
        let idle = Shell::new();
        // Typing at a prompt does not imply a running command.
        working.send(b"sleep 30");
        std::thread::sleep(Duration::from_millis(50));
        assert!(!working.active());
        working.send(b"\n");
        working.wait_activity(true);
        assert!(!idle.active());
        working.send(b"\x03");
        working.wait_activity(false);
        assert!(!idle.active());
    }

    #[test]
    fn background_and_suspended_jobs_remain_active_at_the_prompt() {
        let mut shell = Shell::new();
        shell.send(b"sleep 30 &\n");
        shell.wait_activity(true);
        let deadline = Instant::now() + Duration::from_secs(5);
        while shell.master.process_group_leader() != shell.child.process_id().map(|p| p as i32) {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            shell.active(),
            "background work counts without foreground output"
        );
        shell.send(b"kill -STOP %1\n");
        std::thread::sleep(Duration::from_millis(50));
        assert!(shell.active(), "suspended jobs must still be visible");
        shell.send(b"kill -CONT %1; kill %1; wait\n");
        shell.wait_activity(false);
    }

    #[test]
    fn exec_replacement_and_live_remote_connections_are_active_until_exit() {
        let mut shell = Shell::new();
        assert!(has_work(
            shell.child.process_id(),
            shell.master.process_group_leader(),
            "zsh",
            true,
            false
        ));
        shell.send(b"exec sleep 30\n");
        shell.wait_activity(true);
        shell.child.kill().unwrap();
        shell.child.wait().unwrap();
        shell.wait_activity(false);
        assert!(!has_work(shell.child.process_id(), None, "zsh", true, true));
    }

    #[test]
    fn shell_command_marks_cover_builtins_and_no_pid_never_animates() {
        let shell = Shell::new();
        let pid = shell.child.process_id();
        let foreground = shell.master.process_group_leader();
        assert!(has_work(pid, foreground, "zsh", false, true));
        assert!(!has_work(pid, foreground, "zsh", false, false));
        assert!(!has_work(None, foreground, "zsh", true, true));
    }
}
