//! The `Core`'s behaviour, one concern per module. `Core` itself is declared in the crate root so
//! these modules see its private fields.

pub(crate) mod builtins;
pub(crate) mod commands;
pub(crate) mod custom;
pub(crate) mod events;
pub(crate) mod forms;
pub(crate) mod history;
pub(crate) mod model;
pub(crate) mod native;
pub(crate) mod native_actions;
pub(crate) mod panel;
pub(crate) mod selection;
pub(crate) mod snippets;
