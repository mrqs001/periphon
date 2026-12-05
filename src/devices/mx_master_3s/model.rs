use super::{Model, mouse};
pub const MODEL: Model = Model {
    name: "MX Master 3S",
    kind: "mouse",
    read: mouse::read,
    write: mouse::write,
    ring: false,
};
