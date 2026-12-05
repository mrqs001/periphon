use super::{Model, mouse};
pub const MODEL: Model = Model {
    name: "MX Master 4",
    kind: "mouse",
    read: mouse::read,
    write: mouse::write,
    ring: true,
};
