use compograph_types::Point2;

/// Converts an egui screen position into kernel coordinates.
pub fn egui_to_point(pos: egui::Pos2) -> Point2 {
    Point2::new(pos.x, pos.y)
}

/// Converts kernel coordinates into an egui screen position.
pub fn point_to_egui(point: Point2) -> egui::Pos2 {
    egui::pos2(point.x, point.y)
}

/// Converts an egui delta into a kernel vector.
pub fn egui_to_vec(delta: egui::Vec2) -> compograph_types::Vec2 {
    compograph_types::Vec2::new(delta.x, delta.y)
}
