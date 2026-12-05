use super::{Model, keyboard};
pub const MODEL: Model = Model {
    name: "MX Keys S",
    kind: "keyboard",
    read: keyboard::read,
    write: keyboard::write,
    ring: false,
};
