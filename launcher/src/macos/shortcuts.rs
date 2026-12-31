use std::{ffi::CString, io};

use async_channel::Receiver;
use block2::{Block, RcBlock};

use crate::keybindings::{GroupAction, InstanceAction, PaneAction, TabCommand};

unsafe extern "C" {
    fn mw_listen_for_shortcut(
        name: *const libc::c_char,
        token: *mut i32,
        handler: &Block<dyn Fn(i32)>,
    ) -> u32;
    fn notify_cancel(token: i32) -> u32;
}

#[derive(Clone, Copy)]
pub enum GameShortcut {
    Settings,
    Palette,
    NewTab,
    RenameTab,
    CloseTab,
    NextTab,
    PreviousTab,
    FocusTabBar,
    Pane(PaneAction),
    Group(GroupAction),
    Instance(InstanceAction),
}

pub struct GameShortcuts {
    events: Receiver<GameShortcut>,
    tokens: Vec<i32>,
}

impl GameShortcuts {
    pub fn listen(game_pid: Option<u32>) -> io::Result<Self> {
        let (sender, events) = async_channel::unbounded();
        let mut listener = Self {
            events,
            tokens: Vec::new(),
        };
        let launcher_pid = std::process::id();
        if let Some(pid) = game_pid {
            for command in TabCommand::all() {
                let Some(suffix) = command.game_shortcut_name() else {
                    continue;
                };
                let shortcut = match command {
                    TabCommand::Settings => GameShortcut::Settings,
                    TabCommand::Palette => GameShortcut::Palette,
                    TabCommand::New => GameShortcut::NewTab,
                    TabCommand::Rename => GameShortcut::RenameTab,
                    TabCommand::Close => GameShortcut::CloseTab,
                    TabCommand::Next => GameShortcut::NextTab,
                    TabCommand::Previous => GameShortcut::PreviousTab,
                    TabCommand::Pane(action) => GameShortcut::Pane(action),
                    TabCommand::Group(action) => GameShortcut::Group(action),
                    TabCommand::Instance(action) => GameShortcut::Instance(action),
                    TabCommand::FocusTabBar | TabCommand::Quit => continue,
                };
                listener.register(
                    format!("com.minecraft-workspace.{suffix}.{launcher_pid}.{pid}"),
                    shortcut,
                    &sender,
                )?;
            }
        } else {
            listener.register(
                format!("com.minecraft-workspace.focus-tab-bar.{launcher_pid}"),
                GameShortcut::FocusTabBar,
                &sender,
            )?;
        }
        Ok(listener)
    }

    fn register(
        &mut self,
        name: String,
        shortcut: GameShortcut,
        sender: &async_channel::Sender<GameShortcut>,
    ) -> io::Result<()> {
        let name = CString::new(name)?;
        let sender = sender.clone();
        let handler = RcBlock::new(move |_: i32| {
            let _ = sender.try_send(shortcut);
        });
        let mut token = -1;
        let status = unsafe { mw_listen_for_shortcut(name.as_ptr(), &mut token, &handler) };
        if status != 0 {
            return Err(io::Error::other(format!(
                "notification registration failed ({status})"
            )));
        }
        self.tokens.push(token);
        Ok(())
    }

    pub async fn receive(&self) -> Option<GameShortcut> {
        self.events.recv().await.ok()
    }
}

impl Drop for GameShortcuts {
    fn drop(&mut self) {
        for &token in &self.tokens {
            unsafe { notify_cancel(token) };
        }
    }
}
