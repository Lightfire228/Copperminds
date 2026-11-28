use iced::{Element, keyboard::Key, widget::container};
use iced::widget::{column, text};
use smol_str::StrExt;
use tokio::sync::mpsc::Sender;

use crate::config::{self, Config, ConfigQueue};
use crate::ui::components::vault_stats::{self, VaultStatsComponent};
use crate::ui::key_event::KeyPressed;
use crate::ui::{UIMode};
use crate::vault::command::{VaultCommand, VaultUpdate};


#[derive(Debug)]
pub struct SelectQueue {
    _vault: Sender<VaultCommand>,
    stats:  VaultStatsComponent,
    config: &'static Config,
}

type Task = iced::Task<Message>;

#[derive(Debug)]
pub enum Message {
    VaultUpdate(VaultUpdate),
    VaultStats (vault_stats::Message)
}

#[derive(Debug)]
pub enum Action {
    QueueSelected(&'static ConfigQueue),
    Run          (Task),
}


impl SelectQueue {

    pub fn new(vault: Sender<VaultCommand>, config: &'static Config) -> (Self, Task) {
        let (stats, task) = VaultStatsComponent::new(vault.clone());

        (
            Self {
                stats,
                config,
                _vault: vault,
            },
            task.map(Message::VaultStats)
        )
    }

    pub fn view(&self) -> Element<'_, Message> {

        let queues = self.config.queues.iter().map(|q| {
            text!("{} - {}", &q.key, &q.name).into()
        });

        container(
            column![
                text!("Select queue type"),
                column(queues),
                text!(""),
                self.stats.view().map(Message::VaultStats),
            ],
        )
            .padding(10)
            .into()
    }

    pub fn update(&mut self, message: Message) -> Option<Action> {
        Some(match message {
            Message::VaultUpdate(message) => self.vault_update(message)?,
            Message::VaultStats (message) => self.stats.update(message)?.into(),
        })
    }

    pub fn vault_update(&mut self, message: VaultUpdate) -> Option<Action> {
        self
            .stats
            .update(vault_stats::Message::VaultUpdate(message))
            .map(|x| x.into())
    }

    pub fn handle_key_event(&mut self, key: &KeyPressed) -> Option<Action> {

        if let Some(a) = self.stats.handle_key_event(key) {
            return Some(a.into());
        }

        let Key::Character(key) = &key.key else {
            return None;
        };

        let queue: &'static _ = self.config.queues.iter().find(|q| q.key.to_lowercase_smolstr() == key.to_lowercase_smolstr())?;


        Some(Action::QueueSelected(queue))
    }
}

impl From<SelectQueue> for UIMode {
    fn from(val: SelectQueue) -> Self {
        UIMode::SelectQueue(val)
    }
}

impl From<vault_stats::Action> for Action {
    fn from(val: vault_stats::Action) -> Self {
        match val {
            vault_stats::Action::Run(task) => Action::Run(task.map(Message::VaultStats))
        }
    }
}
