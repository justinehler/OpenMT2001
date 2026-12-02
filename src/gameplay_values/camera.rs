//! Camera poses, fields of view, and orbit or follow parameters.

/// Initial camera eye written when the camera subsystem starts up.
pub const LOAD_TARGET_EYE: [f32; 3] = [0.0, 6.0, -10.0];

/// Default maximum height scalar stored during camera subsystem initialization.
pub const INIT_HEIGHT_LIMIT: f32 = 100.0;

/// Eye position set when resetting the city camera for a fresh world.
pub const WORLD_RESET_EYE: [f32; 3] = [26.0, 586.0, -695.0];

/// Look-at target set when resetting the city camera for a fresh world.
pub const WORLD_RESET_TARGET: [f32; 3] = [26.0, 463.0, -595.0];

/// Initial block-camera orbit centre paired with the fresh city view.
pub const FRESH_CITY_BLOCK_CENTER: [f32; 3] = [51.0, 463.0, -595.0];

/// Initial block-camera orbit angle paired with the fresh city view.
pub const FRESH_CITY_BLOCK_ANGLE: f32 = -std::f32::consts::FRAC_PI_2;

/// Initial block-camera height paired with the fresh city view.
pub const FRESH_CITY_BLOCK_HEIGHT: f32 = 586.0;

/// Initial block-camera radius paired with the fresh city view.
pub const FRESH_CITY_BLOCK_RADIUS: f32 = 100.0;

/// Eye position of the overhead strategic (plan) city view before the Z bias.
pub const STRATEGIC_VIEW_EYE: [f32; 3] = [-220.0, 1050.0, -30.0];

/// Look-at target of the overhead strategic (plan) city view on the ground plane.
pub const STRATEGIC_VIEW_TARGET: [f32; 3] = [STRATEGIC_VIEW_EYE[0], 0.0, STRATEGIC_VIEW_EYE[2]];

/// Vertical field of view in degrees for normal city and strategic views.
pub const CITY_VERTICAL_FOV: f32 = 53.0;

/// Vertical field of view in degrees for the front-end menu orbit camera.
pub const MENU_VERTICAL_FOV: f32 = 45.0;

/// World X and Z centre around which the front-end menu camera orbits.
pub const MENU_ORBIT_CENTER_XZ: [f32; 2] = [-53.0, 44.0];

/// Horizontal orbit radius of the front-end menu camera.
pub const MENU_ORBIT_RADIUS: f32 = 30.0;

/// Eye height of the front-end menu orbit camera.
pub const MENU_ORBIT_EYE_HEIGHT: f32 = 30.0;

/// Default look-at height of the front-end menu orbit camera.
pub const MENU_ORBIT_TARGET_HEIGHT: f32 = 5.0;

/// Elevated look-at height used when returning to the front-end menu after a match.
pub const MENU_ORBIT_RETURN_TARGET_HEIGHT: f32 = 15.0;

/// Starting orbit angle in radians for the front-end menu camera.
pub const MENU_ORBIT_INITIAL_ANGLE: f32 = std::f32::consts::FRAC_PI_2;

/// Per-tick angular increment in radians for the front-end menu orbit camera.
pub const MENU_ORBIT_YAW_STEP: f32 = f32::from_bits(0x3a03126f);

/// Smoothing divisor applied each tick as the menu camera approaches its orbit endpoint.
pub const MENU_ORBIT_FOLLOW_DIVISOR: f64 = 10.0;

/// Look-at centre of the auction room camera.
pub const AUCTION_CAMERA_CENTER: [f32; 3] = [0.0, 5.0, 30.0];

/// Eye height of the auction room camera.
pub const AUCTION_CAMERA_HEIGHT: f32 = 10.0;

/// Horizontal orbit radius of the auction room camera.
pub const AUCTION_CAMERA_RADIUS: f32 = 10.0;

/// Starting orbit angle in radians for the auction room camera.
pub const AUCTION_CAMERA_INITIAL_ANGLE: f32 = std::f32::consts::FRAC_PI_2;

/// Stored angular step parameter initialized for the auction room camera.
pub const AUCTION_CAMERA_YAW_STEP: f32 = 0.0005;

/// Smoothing tick count initialized for the auction room camera.
pub const AUCTION_CAMERA_SMOOTHING_TICKS: u32 = 1;

/// Vertical field of view in degrees for the auction room camera.
pub const AUCTION_CAMERA_VERTICAL_FOV: f32 = 35.0;

/// Default orbit height when focusing a city block.
pub const BLOCK_CAMERA_HEIGHT: f32 = 120.0;

/// Default orbit radius when focusing a city block.
pub const BLOCK_CAMERA_RADIUS: f32 = 80.0;

/// Default orbit angle in radians when entering a city block from strategic view.
pub const BLOCK_CAMERA_INITIAL_ANGLE: f32 = f32::from_bits(0xbfc90fdb);

/// Orbit height when focusing a building with auto-rotate disabled.
pub const BUILDING_CAMERA_MANUAL_HEIGHT: f32 = 90.0;

/// Orbit radius when focusing a building with auto-rotate disabled.
pub const BUILDING_CAMERA_MANUAL_RADIUS: f32 = 75.0;

/// Look-at centre height when focusing a building with auto-rotate enabled.
pub const BUILDING_CAMERA_AUTO_CENTER_Y: f32 = 20.0;

/// Orbit height when focusing a building with auto-rotate enabled.
pub const BUILDING_CAMERA_AUTO_HEIGHT: f32 = 70.0;

/// Orbit radius when focusing a building with auto-rotate enabled.
pub const BUILDING_CAMERA_AUTO_RADIUS: f32 = 45.0;

/// Smoothing tick count initialized when focusing a selected building or actor.
pub const BUILDING_CAMERA_SMOOTHING_TICKS: u32 = 20;

/// Starting orbit angle in radians for a scripted orbit camera.
pub const SCRIPT_ORBIT_INITIAL_ANGLE: f32 = f32::from_bits(0x3fc90fdb);

/// Eye height for a scripted orbit camera.
pub const SCRIPT_ORBIT_HEIGHT: f32 = 100.0;

/// Horizontal orbit radius for a scripted orbit camera.
pub const SCRIPT_ORBIT_RADIUS: f32 = 50.0;

/// Per-tick yaw increment in radians for a scripted orbit camera.
pub const SCRIPT_ORBIT_YAW_STEP: f32 = 0.005;

/// Smoothing tick count initialized for a scripted orbit camera.
pub const SCRIPT_ORBIT_SMOOTHING_TICKS: u32 = 10;

/// Starting orbit angle in radians for a scripted district camera.
pub const SCRIPT_DISTRICT_INITIAL_ANGLE: f32 = f32::from_bits(0xbfc90fdb);

/// Eye height for a scripted district camera.
pub const SCRIPT_DISTRICT_HEIGHT: f32 = 200.0;

/// Fixed orbit radius used by the scripted district camera callback.
pub const SCRIPT_DISTRICT_RADIUS: i32 = 100;

/// Smoothing tick count initialized for a scripted district camera.
pub const SCRIPT_DISTRICT_SMOOTHING_TICKS: u32 = 20;

/// Initial eye height stored when entering third-person resident follow mode.
pub const RESIDENT_FOLLOW_INIT_HEIGHT: f32 = 7.0;

/// Smoothing tick count initialized when entering third-person resident follow mode.
pub const RESIDENT_FOLLOW_SMOOTHING_TICKS: i32 = 10;

/// Vertical eye offset above a resident's position in first-person follow mode.
pub const RESIDENT_FIRST_PERSON_EYE_OFFSET_Y: f32 = 3.0;

/// Forward look-at distance in first-person resident follow mode.
pub const RESIDENT_FIRST_PERSON_LOOK_DISTANCE: f32 = 100.0;

/// Look-at target height above the block plane in third-person resident follow mode.
pub const RESIDENT_THIRD_PERSON_TARGET_Y: f32 = 2.0;

/// Minimum horizontal distance from the block centre in third-person resident follow mode.
pub const RESIDENT_THIRD_PERSON_MIN_RADIUS: f32 = 35.0;

/// Vertical eye offset above the look-at target in third-person resident follow mode.
pub const RESIDENT_THIRD_PERSON_EYE_OFFSET_Y: f32 = 35.0;

/// Distance threshold stored during third-person resident follow updates.
pub const RESIDENT_THIRD_PERSON_THRESHOLD: f32 = 30.0;

/// Default yaw words installed by the target setter.
pub const TARGET_ROTATION_WORDS: [u32; 3] = [0x3fc90fdb, 0, 0];

/// Yaw word installed by the world-reset helper.
pub const WORLD_RESET_YAW_WORD: u32 = 0xbfc90fdb;

/// Smoothing count written by the target and immediate setters.
pub const SETTER_SMOOTHING_TICKS: u32 = 10;

/// Z displacement subtracted by the immediate camera setter.
pub const IMMEDIATE_Z_BIAS: f32 = f32::from_bits(0x3dcccccd);

/// Numerator used for the process camera scale divided by configured width.
pub const INIT_SCALE_NUMERATOR: i32 = 10000;

/// Numerators used for the two external camera scales divided by width.
pub const INIT_EXTERNAL_SCALE_NUMERATORS: [i32; 2] = [8, 80];

/// Kind11's held punctuation radius step.
pub const DISTRICT_RADIUS_KEY_STEP: f32 = 0.5;
/// Kind11's held PageUp/PageDown height and radius steps.
pub const DISTRICT_HEIGHT_KEY_STEP: f32 = 1.;
pub const DISTRICT_HEIGHT_RADIUS_KEY_STEP: f32 = 0.1;
/// Lower height policies and last admitted starting height for raising.
pub const DISTRICT_MIN_HEIGHT: f32 = 25.;
pub const DISTRICT_LOW_MIN_HEIGHT: f32 = 17.;
pub const DISTRICT_RAISE_MAX_HEIGHT: f32 = 199.;
pub const FLYBY_RELOAD_THRESHOLD: f32 = 30.;
