//! The engine as far as the game can tell, without a window, a sound card or a
//! network: what arrives is what the fuzzer says, and what is drawn goes nowhere.

use std::collections::VecDeque;

use redixel::prelude::{
    AudioChannel, Blend, Bloom, Camera2d, Camera3d, ClientId, Color, FontId, GameContext, InputSource,
    InternalResolution, KeyCode, Layer, MouseButton, MusicOptions, NetworkChannel, NetworkEvent, NetworkManager,
    RedixelError, SoundId, TextureId, TextureRegion, Vec2, Vec3,
};
use redixel_core::{InputBind, InputQuery};
use voidstrike::game::Action;

/// How long a frame, and a fixed step, takes.
pub const STEP: f64 = 1.0 / 60.0;

const WINDOW: (u32, u32) = (1280, 720);

/// What the network is about to tell the game.
pub enum Arrival {
    Joined(ClientId),
    Left(ClientId),
    Bytes(ClientId, Vec<u8>),
}

#[derive(Default)]
struct Wire {
    arrivals: VecDeque<Arrival>,
    current:  Vec<u8>,
}

impl NetworkManager for Wire {
    fn poll(&mut self) -> Option<NetworkEvent<'_>> {
        Some(match self.arrivals.pop_front()? {
            Arrival::Joined(client) => NetworkEvent::Connected(client),
            Arrival::Left(client) => NetworkEvent::Disconnected(client),
            Arrival::Bytes(client, bytes) => {
                self.current = bytes;
                NetworkEvent::Message(client, NetworkChannel::ReliableOrdered, &self.current)
            }
        })
    }
    fn send(&mut self, _: ClientId, _: NetworkChannel, _: &[u8]) {}
    fn broadcast(&mut self, _: NetworkChannel, _: &[u8]) {}
    fn is_server(&self) -> bool {
        false
    }
    fn local_client(&self) -> Option<ClientId> {
        None
    }
    fn is_connected(&self) -> bool {
        true
    }
    fn update(&mut self) {}
    fn flush(&mut self) {}
}

/// The one action pressed this frame, if any, and where the mouse is.
#[derive(Default)]
struct Hands {
    pressed: Option<Action>,
    mouse:   Vec2,
}

impl InputQuery<Action> for Hands {
    fn just_pressed(&self, action: Action) -> bool {
        self.pressed.as_ref() == Some(&action)
    }
    fn held(&self, action: Action) -> bool {
        self.just_pressed(action)
    }
    fn just_released(&self, _: Action) -> bool {
        false
    }
    fn key_held(&self, _: KeyCode) -> bool {
        false
    }
    fn key_just_pressed(&self, _: KeyCode) -> bool {
        false
    }
    fn key_just_released(&self, _: KeyCode) -> bool {
        false
    }
    fn mouse_held(&self, _: MouseButton) -> bool {
        false
    }
    fn mouse_just_pressed(&self, _: MouseButton) -> bool {
        false
    }
    fn mouse_just_released(&self, _: MouseButton) -> bool {
        false
    }
    fn mouse_position(&self) -> Option<Vec2> {
        Some(self.mouse)
    }
    fn scroll_delta(&self) -> Vec2 {
        Vec2::ZERO
    }
}

impl InputBind<Action> for Hands {
    fn bind(&mut self, _: Action, _: InputSource) {}
    fn unbind(&mut self, _: Action) {}
    fn clear_bindings(&mut self) {}
}

#[derive(Default)]
pub struct Context {
    wire:       Wire,
    hands:      Hands,
    ticks:      u64,
    resolution: Option<InternalResolution>,
}

impl Context {
    /// Hands the game something from the network at its next step.
    pub fn arrive(&mut self, arrival: Arrival) {
        self.wire.arrivals.push_back(arrival);
    }

    /// Starts another frame, with `pressed` down and the mouse at `mouse`, from
    /// 0 to 1 across the window.
    pub fn next_frame(&mut self, pressed: Option<Action>, mouse: Vec2) {
        self.ticks += 1;
        let surface: Vec2 = Vec2::new(self.surface_width() as f32, self.surface_height() as f32);
        self.hands = Hands {
            pressed,
            mouse: Vec2::new(mouse.x * surface.x, mouse.y * surface.y),
        };
    }
}

impl GameContext<Action> for Context {
    fn exit(&mut self) {}
    fn should_exit(&self) -> bool {
        false
    }
    fn delta_time(&self) -> f64 {
        STEP
    }
    fn elapsed_time(&self) -> f64 {
        self.ticks as f64 * STEP
    }
    fn fixed_delta(&self) -> f64 {
        STEP
    }
    fn fixed_tick(&self) -> u64 {
        self.ticks
    }
    fn fixed_alpha(&self) -> f64 {
        0.0
    }
    fn fps(&self) -> f64 {
        1.0 / STEP
    }
    fn network(&mut self) -> &mut dyn NetworkManager {
        &mut self.wire
    }
    fn set_network(&mut self, _: Box<dyn NetworkManager>) {}
    fn set_internal_resolution(&mut self, resolution: Option<InternalResolution>) {
        self.resolution = resolution;
    }
    fn set_vsync(&mut self, _: bool) {}
    fn vsync(&self) -> bool {
        true
    }
    fn set_frame_rate_limit(&mut self, _: Option<f64>) {}
    fn frame_rate_limit(&self) -> Option<f64> {
        None
    }
    fn set_keep_screen_on(&mut self, _: bool) {}
    fn set_fullscreen(&mut self, _: bool) {}
    fn fullscreen(&self) -> bool {
        false
    }
    fn set_exit_key(&mut self, _: Option<KeyCode>) {}
    fn surface_width(&self) -> u32 {
        self.resolution.map_or(WINDOW.0, |r: InternalResolution| r.width)
    }
    fn surface_height(&self) -> u32 {
        self.resolution.map_or(WINDOW.1, |r: InternalResolution| r.height)
    }
    fn input(&self) -> &dyn InputQuery<Action> {
        &self.hands
    }
    fn input_mut(&mut self) -> &mut dyn InputBind<Action> {
        &mut self.hands
    }
    fn load_texture(&mut self, _: &[u8]) -> TextureId {
        TextureId::new(0)
    }
    fn load_texture_file(&mut self, _: &str) -> TextureId {
        TextureId::new(0)
    }
    fn load_font(&mut self, _: &[u8]) -> FontId {
        FontId::new(0)
    }
    fn load_sound(&mut self, _: &[u8]) -> SoundId {
        SoundId::new(0)
    }
    fn load_sound_file(&mut self, _: &str) -> SoundId {
        SoundId::new(0)
    }
    fn clear_color(&mut self, _: Color) {}
    fn set_layer(&mut self, _: Layer) {}
    fn set_blend(&mut self, _: Blend) {}
    fn set_bloom(&mut self, _: Option<Bloom>) {}
    fn set_camera_2d(&mut self, _: Layer, _: Option<Camera2d>) {}
    fn set_camera_3d(&mut self, _: Camera3d) {}
    fn draw_triangle(&mut self, _: Vec2, _: Vec2, _: Vec2, _: Color) {}
    fn draw_rect(&mut self, _: Vec2, _: Vec2, _: Color) {}
    fn draw_sprite(&mut self, _: Vec2, _: Vec2, _: TextureId) {}
    fn draw_sprite_tinted(&mut self, _: Vec2, _: Vec2, _: TextureId, _: Color) {}
    fn draw_sprite_region(&mut self, _: Vec2, _: Vec2, _: TextureId, _: TextureRegion, _: Color) {}
    fn draw_text(&mut self, _: FontId, _: &str, _: Vec2, _: f32, _: Color) {}
    fn measure_text(&self, _: FontId, text: &str, size: f32) -> Vec2 {
        Vec2::new(text.len() as f32 * size, size)
    }
    fn draw_triangle_3d(&mut self, _: Vec3, _: Vec3, _: Vec3, _: Color) {}
    fn draw_triangle_3d_textured(&mut self, _: [Vec3; 3], _: [Vec2; 3], _: TextureId) {}
    fn draw_triangle_3d_textured_tinted(&mut self, _: [Vec3; 3], _: [Vec2; 3], _: TextureId, _: Color) {}
    fn play_sound(&mut self, _: SoundId) {}
    fn play_sound_with(&mut self, _: SoundId, _: f32, _: f32) {}
    fn play_music(&mut self, _: SoundId) {}
    fn play_music_with(&mut self, _: SoundId, _: MusicOptions) {}
    fn play_music_layers(&mut self, _: &[(SoundId, f32)], _: MusicOptions) {}
    fn set_music_layer_volume(&mut self, _: usize, _: f32, _: f32) {}
    fn set_music_speed(&mut self, _: f32, _: f32) {}
    fn stop_music(&mut self) {}
    fn stop_music_fade(&mut self, _: f32) {}
    fn master_volume(&self) -> f32 {
        1.0
    }
    fn set_master_volume(&mut self, _: f32) {}
    fn channel_volume(&self, _: AudioChannel) -> f32 {
        1.0
    }
    fn set_channel_volume(&mut self, _: AudioChannel, _: f32) {}
    fn take_error(&mut self) -> Option<RedixelError> {
        None
    }
}
