mod history;
mod persistence;
mod scroll;
mod subscription;
mod update;

#[cfg(test)]
mod tests;

use super::{AppModel, Message};
use cosmic::iced::Subscription;
use cosmic::prelude::*;

pub(super) fn subscription(app: &AppModel) -> Subscription<Message> {
    subscription::subscription(app)
}

pub(super) fn update(app: &mut AppModel, message: Message) -> Task<cosmic::Action<Message>> {
    update::update(app, message)
}

/// Applies the history limits of the settings after they were loaded.
pub(super) fn reconcile_history(app: &mut AppModel) {
    history::reconcile_limits(&mut app.history, &app.settings);
    app.recompute_filtered_indices();
}

/// Records a change of the history for the next save.
pub(super) fn save_history_if_due(app: &mut AppModel) -> Task<cosmic::Action<Message>> {
    persistence::save_history_if_due(app)
}

pub(super) fn prewarm_for_first_popup(app: &mut AppModel) {
    update::warm_thumbnail_handles(app);
}
