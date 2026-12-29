use super::*;
use crate::app::view;
use cosmic::Element;
use cosmic::iced::core::widget::operation::{Operation, Scrollable};
use cosmic::iced::core::{Layout, widget::Tree};
use cosmic::iced::window::Id as WindowId;
use cosmic::iced::{Font, Point, Rectangle, Size, Vector};

/// Laid-out popup with its widget tree, ready to run operations on.
struct LaidOut<'a> {
    element: Element<'a, Message>,
    tree: Tree,
    node: cosmic::iced::advanced::layout::Node,
    renderer: cosmic::Renderer,
}

fn laid_out_popup<'a>(app: &'a AppModel, popup: WindowId) -> LaidOut<'a> {
    let mut element = view::view_window(app, popup);
    let renderer = cosmic::Renderer::new(Font::default(), 14.0.into());
    let mut tree = Tree::new(element.as_widget());
    let node = element.as_widget_mut().layout(
        &mut tree,
        &renderer,
        &cosmic::iced::advanced::layout::Limits::new(Size::ZERO, Size::new(360.0, 580.0)),
    );
    LaidOut {
        element,
        tree,
        node,
        renderer,
    }
}

/// Brings the popup to the state it has while open, with `count` entries.
fn open_popup(count: usize, text: &str) -> (AppModel, WindowId) {
    let mut app = AppModel::default();
    let popup = WindowId::unique();
    app.popup = Some(popup);
    app.popup_surface = Some(crate::app::model::PopupSurface::LayerSurface);
    app.popup_controls_ready = true;
    app.toggle_popup_placement =
        Some(crate::app::surfaces::TogglePopupPlacement::ActiveMonitorStrip);
    for _ in 0..count {
        app.history.push_back(text_item(text, false));
    }
    app.recompute_filtered_indices();
    (app, popup)
}

fn operate(popup: &mut LaidOut<'_>, operation: &mut dyn Operation<()>) {
    popup.element.as_widget_mut().operate(
        &mut popup.tree,
        Layout::new(&popup.node),
        &popup.renderer,
        operation,
    );
}

/// Where the history scrollable and one of its rows are on screen.
#[derive(Default)]
struct Locate {
    row: usize,
    viewport: Option<Rectangle>,
    scrolled: Option<Rectangle>,
    translation: Option<Vector>,
}

impl Operation<()> for Locate {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<()>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&cosmic::iced::core::widget::Id>, bounds: Rectangle) {
        if id == Some(&crate::app::view::row_id(self.row)) {
            self.scrolled = Some(bounds);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&cosmic::iced::core::widget::Id>,
        bounds: Rectangle,
        _: Rectangle,
        translation: Vector,
        _: &mut dyn Scrollable,
    ) {
        if id == Some(&crate::app::history_scroll_id()) {
            self.viewport = Some(bounds);
            self.translation = Some(translation);
        }
    }
}

fn locate(popup: &mut LaidOut<'_>, row: usize) -> (Rectangle, Rectangle) {
    let mut locate = Locate {
        row,
        ..Default::default()
    };
    operate(popup, &mut locate);
    // Row bounds are relative to the content; the translation puts them on screen.
    (
        locate.scrolled.unwrap() - locate.translation.unwrap(),
        locate.viewport.unwrap(),
    )
}

async fn show(popup: &mut LaidOut<'_>, row: usize) {
    let task = scroll::scroll_selection_into_view(&AppModel::default(), row);
    // Take the single action instead of draining the stream: the stream stays
    // open until the runtime has run the operation, which is what happens next.
    let mut stream = cosmic::iced::runtime::task::into_stream(task).unwrap();
    let action = cosmic::iced::futures::StreamExt::next(&mut stream)
        .await
        .expect("scrolling produces one widget operation");
    let cosmic::iced::runtime::Action::Widget(mut operation) = action else {
        panic!("scrolling must be a widget operation");
    };
    operate(popup, operation.as_mut());
}

#[test]
fn scroll_shortfall_is_signed_and_zero_for_a_visible_row() {
    let viewport = Rectangle::new(Point::new(0.0, 100.0), Size::new(300.0, 200.0));
    assert_eq!(
        scroll::scroll_shortfall(
            Rectangle::new(Point::new(0.0, 120.0), Size::new(300.0, 40.0)),
            viewport
        ),
        0.0
    );
    // Above the viewport: scroll up.
    assert_eq!(
        scroll::scroll_shortfall(
            Rectangle::new(Point::new(0.0, 60.0), Size::new(300.0, 40.0)),
            viewport
        ),
        -40.0
    );
    // Below it: scroll down by the part that hangs out.
    assert_eq!(
        scroll::scroll_shortfall(
            Rectangle::new(Point::new(0.0, 250.0), Size::new(300.0, 90.0)),
            viewport
        ),
        40.0
    );
}

#[tokio::test]
async fn selection_scrolls_until_its_row_is_fully_visible() {
    for text in [
        "short",
        "a longer entry\nwith a second line\nand a third one",
    ] {
        let (app, popup_id) = open_popup(60, text);
        let mut popup = laid_out_popup(&app, popup_id);

        // Nothing to do while the first rows are on screen.
        let (row, viewport) = locate(&mut popup, 1);
        assert_eq!(scroll::scroll_shortfall(row, viewport), 0.0, "{text:?}");

        for row_index in [10, 30, 59] {
            show(&mut popup, row_index).await;
            let (row, viewport) = locate(&mut popup, row_index);
            assert!(
                row.y >= viewport.y - 0.5
                    && row.y + row.height <= viewport.y + viewport.height + 0.5,
                "{text:?}: row {row_index} at {row:?} outside {viewport:?}"
            );
        }

        // Back to the top.
        show(&mut popup, 0).await;
        let (row, viewport) = locate(&mut popup, 0);
        assert!(
            (row.y - viewport.y).abs() < 0.5,
            "{text:?}: {row:?} vs {viewport:?}"
        );
    }
}

#[tokio::test]
async fn rows_without_the_requested_index_leave_the_scroll_untouched() {
    let (app, popup_id) = open_popup(3, "short");
    let mut popup = laid_out_popup(&app, popup_id);
    let before = locate(&mut popup, 2);
    show(&mut popup, 500).await;
    assert_eq!(locate(&mut popup, 2), before);
}
