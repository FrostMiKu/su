use mirui::input::event::input::{Magnify, PointerButton, PointerDown, PointerMove, Wheel};
use mirui::prelude::*;

use super::{GraphCanvas, physics::Vec2, scene::Scene};
use crate::bridge::open_page;

impl Scene {
    fn local(&self, x: Fixed, y: Fixed) -> Vec2 {
        Vec2::new(x.to_f32(), y.to_f32()) - self.origin
    }
}

#[event]
pub fn down(node: entity!(), ev: event!(PointerDown), views: query!(GraphCanvas)) -> bool {
    let Some(view) = views.get(node) else {
        return false;
    };
    if ev.button != PointerButton::Secondary {
        return false;
    }
    let scene = view.scene.borrow();
    let id = scene.hit(scene.local(ev.x, ev.y)).map(|i| scene.page(i).id);
    view.state.set_graph_focus(id);
    true
}

#[event]
pub fn hover(node: entity!(), ev: event!(PointerMove), views: query!(GraphCanvas)) {
    if let Some(view) = views.get(node) {
        let mut scene = view.scene.borrow_mut();
        let i = scene.hit(scene.local(ev.x, ev.y));
        scene.set_hover(i);
    }
}

#[event]
pub fn leave(node: entity!(), ev: event!(HoverChanged), views: query!(GraphCanvas)) {
    if !ev.hovered
        && let Some(view) = views.get(node)
    {
        view.scene.borrow_mut().set_hover(None);
    }
}

#[event]
pub fn tap(node: entity!(), ev: event!(Tap), views: query!(GraphCanvas)) -> bool {
    let Some(v) = views.get(node) else {
        return false;
    };
    let mut scene = v.scene.borrow_mut();
    if let Some(i) = scene.hit(scene.local(ev.x, ev.y)) {
        let name = scene.page(i).name.clone();
        scene.set_hover(None);
        drop(scene);
        open_page(&v.bus, &v.nav, &v.editor, &v.suggest, name);
    }
    true
}

#[event]
pub fn drag_start(node: entity!(), ev: event!(DragStart), views: query!(GraphCanvas)) -> bool {
    let Some(v) = views.get(node) else {
        return false;
    };
    let mut scene = v.scene.borrow_mut();
    let p = scene.local(ev.x, ev.y);
    scene.begin_drag(p);
    true
}

#[event]
pub fn drag_move(node: entity!(), ev: event!(DragMove), views: query!(GraphCanvas)) -> bool {
    let Some(v) = views.get(node) else {
        return false;
    };
    let mut scene = v.scene.borrow_mut();
    let p = scene.local(ev.x, ev.y);
    scene.drag_to(p);
    true
}

#[event]
pub fn drag_end(node: entity!(), _ev: event!(DragEnd), views: query!(GraphCanvas)) {
    if let Some(v) = views.get(node) {
        v.scene.borrow_mut().end_drag();
    }
}

#[event]
pub fn drag_cancel(node: entity!(), _ev: event!(DragCancel), views: query!(GraphCanvas)) {
    if let Some(v) = views.get(node) {
        v.scene.borrow_mut().end_drag();
    }
}

fn zoom(view: Option<&GraphCanvas>, x: Fixed, y: Fixed, factor: f32) -> bool {
    let Some(v) = view else { return false };
    let mut scene = v.scene.borrow_mut();
    let p = scene.local(x, y);
    scene.zoom_at(p, factor.clamp(0.5, 2.));
    true
}

#[event]
pub fn wheel(node: entity!(), ev: event!(Wheel), views: query!(GraphCanvas)) -> bool {
    zoom(views.get(node), ev.x, ev.y, (ev.dy.to_f32() * 0.006).exp())
}

#[event]
pub fn magnify(node: entity!(), ev: event!(Magnify), views: query!(GraphCanvas)) -> bool {
    zoom(views.get(node), ev.x, ev.y, 1. + ev.delta.to_f32())
}

#[event]
pub fn pinch(node: entity!(), ev: event!(Pinch), views: query!(GraphCanvas)) -> bool {
    zoom(views.get(node), ev.x, ev.y, ev.scale_delta.to_f32())
}
