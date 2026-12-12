//! Capture at the live Session/UI transaction boundary, before the worker is
//! blocked for synchronous camera/UI dispatch. No Scene or Host requests.
use crate::block_information::{self, land_rent};
#[derive(Clone, Debug)]
pub struct Category {
    pub label: u32,
    pub metadata_group: u8,
    pub title: u32,
    pub color: u32,
    pub available: u8,
    pub rights: u32,
    pub offer_pending: u8,
    pub rights_pending: u8,
    pub owner_reference: u32,
    pub owner_slot: i32,
    pub owner_name: Vec<u8>,
    pub value: openmt2001::x87::Sum,
    pub selected_amount: f32,
    pub summary: Vec<block_information::Row>,
    pub land: Vec<land_rent::Row>,
}
#[derive(Clone, Debug)]
pub struct Inputs {
    pub categories: Vec<Category>,
    pub utility_labels: [u32; 4],
    pub other_labels: [u32; 4],
    pub current_reference: u32,
    pub current_slot: u8,
    pub mode_titles: [u32; 3],
    pub mode_images: [u32; 3],
    pub info_titles: [u32; 5],
    pub info_images: [u32; 5],
    pub special_image: u32,
    pub inset: f64,
    pub currency_symbol: Vec<u8>,
    pub currency_suffix: bool,
}
