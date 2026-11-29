use super::transport_interface_mode;

#[test]
fn auction_audio_mode_overrides_strategic_until_room_is_restored() {
    for strategic in [false, true] {
        assert_eq!(transport_interface_mode(true, strategic), 1);
        assert_eq!(
            transport_interface_mode(false, strategic),
            if strategic { 3 } else { 0 }
        );
    }
}
