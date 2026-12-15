//! Edits the same plan configuration used by the dashboard and the server.

use std::collections::VecDeque;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::config::{Config, Plan, Room, normalize_id};
use crate::view::inside;

type Point = [f64; 2];
const HISTORY_LIMIT: usize = 50;

#[derive(Deserialize)]
#[serde(tag = "edit", rename_all = "snake_case")]
pub enum Edit {
    AddRoom {
        name: String,
        points: Vec<Point>,
        snap: Option<f64>,
    },
    UpdateRoom {
        room: String,
        name: String,
        outside: bool,
        small: bool,
    },
    MoveRoom {
        room: String,
        delta: Point,
        snap: Option<f64>,
    },
    RemoveRoom {
        room: String,
    },
    SetWalls {
        points: Vec<Point>,
        snap: Option<f64>,
    },
    ClearWalls,
    MoveCorner {
        room: Option<String>,
        corner: usize,
        at: Point,
        snap: Option<f64>,
    },
    InsertCorner {
        room: Option<String>,
        corner: usize,
    },
    RemoveCorner {
        room: Option<String>,
        corner: usize,
    },
    NameSensor {
        sensor: String,
        name: String,
    },
    PlaceSensor {
        sensor: String,
        at: Point,
        snap: Option<f64>,
    },
    UnplaceSensor {
        sensor: String,
    },
    IgnoreSensor {
        sensor: String,
        ignored: bool,
    },
    RemoveSensor {
        sensor: String,
    },
}

pub struct Editor {
    original: Config,
    current: Config,
    undo: VecDeque<Config>,
    redo: Vec<Config>,
}

#[derive(Serialize)]
pub struct Snapshot<'a> {
    pub document: &'a Config,
    pub grid: f64,
    pub dirty: bool,
    pub can_undo: bool,
    pub can_redo: bool,
}

impl Editor {
    pub fn open(json: &str) -> Result<Self> {
        let mut current = Config::parse(json)?;
        current.plan.get_or_insert_with(|| Plan {
            view_box: [0.0, 0.0, 1000.0, 700.0],
            outline: Vec::new(),
            rooms: Vec::new(),
        });
        Ok(Self {
            original: current.clone(),
            current,
            undo: VecDeque::new(),
            redo: Vec::new(),
        })
    }

    pub fn snapshot(&self) -> Snapshot<'_> {
        Snapshot {
            document: &self.current,
            grid: grid_spacing(self.current.plan.as_ref().unwrap()),
            dirty: self.current != self.original,
            can_undo: !self.undo.is_empty(),
            can_redo: !self.redo.is_empty(),
        }
    }

    pub fn apply(&mut self, edit: Edit) -> Result<()> {
        let mut next = self.current.clone();
        apply(&mut next, edit)?;
        next.check()?;
        if next != self.current {
            self.undo
                .push_back(std::mem::replace(&mut self.current, next));
            if self.undo.len() > HISTORY_LIMIT {
                self.undo.pop_front();
            }
            self.redo.clear();
        }
        Ok(())
    }

    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop_back() {
            self.redo
                .push(std::mem::replace(&mut self.current, previous));
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo
                .push_back(std::mem::replace(&mut self.current, next));
        }
    }

    pub fn config(&self) -> Result<String> {
        let mut doc = self.current.clone();
        let plan = doc.plan.as_mut().unwrap();
        if plan.rooms.is_empty() && plan.outline.is_empty() {
            doc.plan = None;
        } else {
            let [x, y, w, h] = plan.view_box;
            let pad = grid_spacing(plan);
            let (mut left, mut top, mut right, mut bottom) = (x, y, x + w, y + h);
            for [px, py] in plan
                .rooms
                .iter()
                .flat_map(|r| r.points.iter().copied())
                .chain(plan.outline.iter().copied())
                .chain(doc.sensors.values().filter_map(|s| Some([s.x?, s.y?])))
                .chain(
                    doc.air_conditioners
                        .values()
                        .filter_map(|a| Some([a.x?, a.y?])),
                )
            {
                left = left.min(px - pad);
                top = top.min(py - pad);
                right = right.max(px + pad);
                bottom = bottom.max(py + pad);
            }
            plan.view_box = [left, top, right - left, bottom - top];
        }
        doc.check()?;
        Ok(serde_json::to_string_pretty(&doc)?)
    }
}

fn apply(doc: &mut Config, edit: Edit) -> Result<()> {
    let plan = doc.plan.as_mut().unwrap();
    match edit {
        Edit::AddRoom { name, points, snap } => {
            let points = points
                .into_iter()
                .map(|p| snapped(plan, p, snap, None, false))
                .collect::<Result<Vec<_>>>()?;
            validate_polygon(&points)?;
            let id = (1..)
                .map(|n| format!("room-{n}"))
                .find(|id| plan.rooms.iter().all(|r| &r.id != id))
                .unwrap();
            plan.rooms.push(Room {
                id,
                name: room_name(&name)?,
                points,
                label: None,
                label_angle: None,
                small: false,
                outside: false,
            });
        }
        Edit::UpdateRoom {
            room,
            name,
            outside,
            small,
        } => {
            let room = find_room(plan, &room)?;
            room.name = room_name(&name)?;
            room.outside = outside;
            room.small = small;
        }
        Edit::MoveRoom { room, delta, snap } => {
            let first = *find_room(plan, &room)?
                .points
                .first()
                .context("Room has no corners.")?;
            let target = snapped(plan, plus(first, delta), snap, Some(&room), false)?;
            let delta = subtract(target, first);
            let group = find_room(plan, &room)?;
            for point in &mut group.points {
                *point = coordinate(plus(*point, delta))?;
            }
            if let Some(label) = group.label.as_mut() {
                *label = coordinate(plus(*label, delta))?;
            }
            for sensor in doc
                .sensors
                .values_mut()
                .filter(|s| s.room.as_deref() == Some(&room))
            {
                if let (Some(x), Some(y)) = (sensor.x, sensor.y) {
                    let [x, y] = coordinate(plus([x, y], delta))?;
                    (sensor.x, sensor.y) = (Some(x), Some(y));
                }
            }
            for unit in doc
                .air_conditioners
                .values_mut()
                .filter(|a| a.room.as_deref() == Some(&room))
            {
                if let (Some(x), Some(y)) = (unit.x, unit.y) {
                    let [x, y] = coordinate(plus([x, y], delta))?;
                    (unit.x, unit.y) = (Some(x), Some(y));
                }
            }
        }
        Edit::RemoveRoom { room } => {
            find_room(plan, &room)?;
            plan.rooms.retain(|r| r.id != room);
            for s in doc
                .sensors
                .values_mut()
                .filter(|s| s.room.as_deref() == Some(&room))
            {
                (s.room, s.x, s.y) = (None, None, None);
            }
            for a in doc
                .air_conditioners
                .values_mut()
                .filter(|a| a.room.as_deref() == Some(&room))
            {
                (a.room, a.x, a.y) = (None, None, None);
            }
        }
        Edit::SetWalls { points, snap } => {
            let points = points
                .into_iter()
                .map(|p| snapped(plan, p, snap, None, true))
                .collect::<Result<Vec<_>>>()?;
            validate_polygon(&points)?;
            plan.outline = points;
        }
        Edit::ClearWalls => plan.outline.clear(),
        Edit::MoveCorner {
            room,
            corner,
            at,
            snap,
        } => {
            let point = snapped(plan, at, snap, room.as_deref(), room.is_none())?;
            let points = vertices(plan, room.as_deref())?;
            *points.get_mut(corner).context("No corner is selected.")? = point;
            validate_polygon(points)?;
        }
        Edit::InsertCorner { room, corner } => {
            let points = vertices(plan, room.as_deref())?;
            let first = *points.get(corner).context("No corner is selected.")?;
            let end = points[(corner + 1) % points.len()];
            points.insert(
                corner + 1,
                [(first[0] + end[0]) / 2.0, (first[1] + end[1]) / 2.0],
            );
        }
        Edit::RemoveCorner { room, corner } => {
            let points = vertices(plan, room.as_deref())?;
            points.get(corner).context("No corner is selected.")?;
            points.remove(corner);
            validate_polygon(points)?;
        }
        Edit::NameSensor { sensor, name } => {
            let name = name.trim();
            doc.sensors.entry(sensor_id(&sensor)?).or_default().name =
                (!name.is_empty()).then(|| name.to_owned());
        }
        Edit::PlaceSensor { sensor, at, snap } => {
            // Snap sensors to the grid, but don't pull them onto room corners.
            let [x, y] = snapped(plan, at, snap.map(|_| 0.0), None, true)?;
            let id = sensor_id(&sensor)?;
            if doc.ignored.contains(&id) {
                bail!("Unignore the thermometer before placing it.");
            }
            let place = doc.sensors.entry(id).or_default();
            place.x = Some(x);
            place.y = Some(y);
            place.room = plan
                .rooms
                .iter()
                .rev()
                .find(|r| inside([x, y], &r.points))
                .map(|r| r.id.clone());
        }
        Edit::UnplaceSensor { sensor } => {
            if let Some(s) = doc.sensors.get_mut(&sensor_id(&sensor)?) {
                (s.room, s.x, s.y) = (None, None, None);
            }
        }
        Edit::IgnoreSensor { sensor, ignored } => {
            let id = sensor_id(&sensor)?;
            if ignored {
                doc.ignored.insert(id);
            } else {
                doc.ignored.remove(&id);
            }
        }
        Edit::RemoveSensor { sensor } => {
            let id = sensor_id(&sensor)?;
            doc.sensors.remove(&id);
            doc.ignored.remove(&id);
        }
    }
    Ok(())
}

fn room_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        bail!("Enter a room name.");
    }
    Ok(name.into())
}

fn sensor_id(id: &str) -> Result<String> {
    normalize_id(id.trim())
        .context("Enter the four hexadecimal digits on the thermometer, such as A1B2.")
}

fn find_room<'a>(plan: &'a mut Plan, id: &str) -> Result<&'a mut Room> {
    plan.rooms
        .iter_mut()
        .find(|room| room.id == id)
        .context("Select a room first.")
}

fn vertices<'a>(plan: &'a mut Plan, room: Option<&str>) -> Result<&'a mut Vec<Point>> {
    match room {
        Some(id) => Ok(&mut find_room(plan, id)?.points),
        None => Ok(&mut plan.outline),
    }
}

fn grid_spacing(plan: &Plan) -> f64 {
    let desired = plan.view_box[2].max(plan.view_box[3]).max(1.0) / 40.0;
    10.0_f64.powf(desired.log10().round())
}

fn coordinate([x, y]: Point) -> Result<Point> {
    if ![x, y].into_iter().all(|p| p.is_finite() && p.abs() <= 1e9) {
        bail!("The point is outside the plan’s coordinate range.");
    }
    Ok([x, y])
}

fn snapped(
    plan: &Plan,
    p: Point,
    radius: Option<f64>,
    skip: Option<&str>,
    skip_walls: bool,
) -> Result<Point> {
    let [x, y] = coordinate(p)?;
    let Some(radius) = radius else {
        return Ok([round(x), round(y)]);
    };
    let dist = |q: Point| (q[0] - x).hypot(q[1] - y);
    if radius > 0.0 {
        let walls = if skip_walls { &[][..] } else { &plan.outline };
        let nearest = plan
            .rooms
            .iter()
            .filter(|room| Some(room.id.as_str()) != skip)
            .flat_map(|room| room.points.iter().copied())
            .chain(walls.iter().copied())
            .filter(|&p| dist(p) <= radius)
            .min_by(|&a, &b| dist(a).total_cmp(&dist(b)));
        if let Some(point) = nearest {
            return coordinate(point);
        }
    }
    let step = grid_spacing(plan);
    coordinate([(x / step).round() * step, (y / step).round() * step])
}

fn round(x: f64) -> f64 {
    (10.0 * x).round() / 10.0
}
fn plus([x, y]: Point, [a, b]: Point) -> Point {
    [x + a, y + b]
}
fn subtract([x, y]: Point, [a, b]: Point) -> Point {
    [x - a, y - b]
}
fn cross([a, b]: Point, [c, d]: Point) -> f64 {
    a * d - b * c
}

fn validate_polygon(points: &[Point]) -> Result<()> {
    let n = points.len();
    if n < 3 {
        bail!("A polygon needs at least three corners.");
    }
    let mut area = 0.0;
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        if a == b {
            bail!("Two neighboring corners have the same position.");
        }
        area += cross(subtract(a, points[0]), subtract(b, points[0]));
        let from = if i == 0 { n - 1 } else { n };
        for j in i + 2..from {
            if intersects(a, b, points[j], points[(j + 1) % n]) {
                bail!("The sides of a polygon cannot cross or touch themselves.");
            }
        }
    }
    if area.abs() < 1e-8 {
        bail!("The polygon needs an area.");
    }
    Ok(())
}

fn intersects(a: Point, b: Point, c: Point, d: Point) -> bool {
    let orient = |a, b, p| cross(subtract(b, a), subtract(p, a));
    let on = |a: Point, b: Point, p: Point| {
        (0..2).all(|i| (a[i].min(b[i])..=a[i].max(b[i])).contains(&p[i]))
    };
    let (u, v, w, x) = (
        orient(a, b, c),
        orient(a, b, d),
        orient(c, d, a),
        orient(c, d, b),
    );
    (u * v < 0.0 && w * x < 0.0)
        || (u == 0.0 && on(a, b, c))
        || (v == 0.0 && on(a, b, d))
        || (w == 0.0 && on(c, d, a))
        || (x == 0.0 && on(c, d, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn polygon() -> Vec<Point> {
        vec![[20.0, 20.0], [400.0, 20.0], [400.0, 360.0], [20.0, 360.0]]
    }

    #[test]
    fn edits_roundtrip_and_can_be_undone_and_redone() {
        let mut e =
            Editor::open(r#"{"title":"Flat","sensors":{"ABCD":{"name":"Office"}}}"#).unwrap();
        e.apply(Edit::AddRoom {
            name: "Kitchen".into(),
            points: polygon(),
            snap: Some(0.0),
        })
        .unwrap();
        e.apply(Edit::SetWalls {
            points: polygon(),
            snap: None,
        })
        .unwrap();
        e.apply(Edit::PlaceSensor {
            sensor: "ab:cd".into(),
            at: [100.0, 100.0],
            snap: None,
        })
        .unwrap();
        e.apply(Edit::MoveRoom {
            room: "room-1".into(),
            delta: [40.0, 0.0],
            snap: None,
        })
        .unwrap();
        assert_eq!(e.current.sensors["ABCD"].x, Some(140.0));
        assert_eq!(e.current.sensors["ABCD"].room.as_deref(), Some("room-1"));
        e.undo();
        assert_eq!(e.current.sensors["ABCD"].x, Some(100.0));
        e.redo();
        e.apply(Edit::IgnoreSensor {
            sensor: "ABCD".into(),
            ignored: true,
        })
        .unwrap();
        let roundtrip = Config::parse(&e.config().unwrap()).unwrap();
        assert!(roundtrip.ignored.contains("ABCD"));
        assert_eq!(roundtrip.plan.unwrap().outline, polygon());
        assert_eq!(roundtrip.sensors["ABCD"].name.as_deref(), Some("Office"));
        assert!(e.snapshot().dirty);
        assert!(!e.snapshot().can_redo);
    }

    #[test]
    fn a_bad_corner_move_leaves_the_document_and_history_alone() {
        let mut e = Editor::open(include_str!("../../examples/config.json")).unwrap();
        let first = e.current.plan.as_ref().unwrap().rooms[0].clone();
        assert!(
            e.apply(Edit::MoveCorner {
                room: Some(first.id.clone()),
                corner: 1,
                at: first.points[0],
                snap: None,
            })
            .is_err()
        );
        assert!(!e.snapshot().dirty);
        assert!(!e.snapshot().can_undo);
        e.apply(Edit::InsertCorner {
            room: Some(first.id.clone()),
            corner: 0,
        })
        .unwrap();
        assert_eq!(
            e.current.plan.as_ref().unwrap().rooms[0].points.len(),
            first.points.len() + 1
        );
        e.apply(Edit::RemoveCorner {
            room: Some(first.id),
            corner: 1,
        })
        .unwrap();
        assert!(!e.snapshot().dirty);
    }

    #[test]
    fn removing_a_room_unplaces_the_thermometer_without_forgetting_its_name() {
        let mut e = Editor::open(include_str!("../../examples/config.json")).unwrap();
        let (id, sensor) = e
            .current
            .sensors
            .iter()
            .find(|(_, s)| s.room.is_some())
            .unwrap();
        let (id, room, name) = (
            id.clone(),
            sensor.room.clone().unwrap(),
            sensor.name.clone(),
        );
        e.apply(Edit::RemoveRoom { room }).unwrap();
        let sensor = &e.current.sensors[&id];
        assert_eq!((&sensor.room, sensor.x, sensor.y), (&None, None, None));
        assert_eq!(sensor.name, name);
        Config::parse(&e.config().unwrap()).unwrap();
    }

    #[test]
    fn snaps_to_the_existing_corner_and_validates_crossing_edges() {
        let mut e = Editor::open("{}").unwrap();
        e.apply(Edit::AddRoom {
            name: "Bedroom".into(),
            points: polygon(),
            snap: None,
        })
        .unwrap();
        e.apply(Edit::SetWalls {
            points: vec![[21.0, 21.0], [399.0, 19.0], [399.0, 362.0], [22.0, 359.0]],
            snap: Some(8.0),
        })
        .unwrap();
        assert_eq!(e.current.plan.as_ref().unwrap().outline, polygon());
        assert!(
            e.apply(Edit::SetWalls {
                points: vec![[0.0, 0.0], [5.0, 5.0], [0.0, 5.0], [5.0, 0.0]],
                snap: None,
            })
            .is_err()
        );
    }
}
