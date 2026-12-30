use gpui::{IntoElement, Role, div, prelude::*};

use crate::backend::{LaunchProgress, ProgressStatus};

// Keep the aggregate and individual transfer values available to assistive
// technology while the pane displays only the shared loading artwork.
pub(super) fn accessibility(launch_id: &str, progress: &LaunchProgress) -> impl IntoElement {
    let id = format!("launch-progress/{launch_id}");
    div()
        .id(id.clone())
        .accessibility_id(id.clone())
        .role(Role::Group)
        .aria_label("Launch progress")
        .absolute()
        .inset_0()
        .child(indicator(format!("{id}/overall"), &progress.status))
        .when(!progress.subtasks.is_empty(), |panel| {
            let id = format!("{id}/downloads");
            panel.child(
                div()
                    .id(id.clone())
                    .accessibility_id(id.clone())
                    .role(Role::Group)
                    .aria_label("Active launch tasks")
                    .absolute()
                    .inset_0()
                    .children(
                        progress
                            .subtasks
                            .iter()
                            .map(|task| indicator(format!("{id}/{}", task.id), &task.status)),
                    ),
            )
        })
}

fn indicator(id: String, status: &ProgressStatus) -> impl IntoElement {
    let range = status.range();
    let count = range.map(|(current, total)| format!("{current} / {total}"));
    let detail = if status.details.is_empty() {
        count.as_deref()
    } else {
        Some(status.details.as_str())
    };
    div()
        .id(id.clone())
        .accessibility_id(id)
        .role(Role::ProgressIndicator)
        .aria_label(status.message.clone())
        .aria_description(
            count
                .as_deref()
                .or(detail)
                .unwrap_or("In progress")
                .to_owned(),
        )
        .when_some(range, |row, (current, total)| {
            row.aria_min_numeric_value(0.)
                .aria_max_numeric_value(total as f64)
                .aria_numeric_value(current as f64)
        })
        .absolute()
        .inset_0()
}
