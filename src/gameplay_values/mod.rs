//! Numeric gameplay parameters of the original game.
//!
//! These are the version 1.4 values, used for every copy of the game, whichever
//! version the player supplies. They are the engine's own named tables, kept
//! together here so that they can be reviewed, or removed, as one.
//!
//! This module holds numbers only. It must never contain code bytes from the
//! original executables, game text, or art, sound or video: those are read from
//! the player's own files. A test rejects string and character literals here.
//!
//! The game-data layer inserts each value under the item key of the same name,
//! so code that needs one asks the store for it as for any other game data.
pub mod ai;
pub mod ai_weights;
pub mod appearance;
pub mod audio;
pub mod behaviour;
pub mod board_blocks;
pub mod camera;
pub mod cards;
pub mod economy;
pub mod fireworks;
pub mod models;
pub mod panels;
pub mod players;
pub mod process;
pub mod render;
pub mod residents;
pub mod saved_view;
pub mod scene;
pub mod smoke;
pub mod street;
pub mod transport;
pub mod world;
