use super::*;

impl AiScript {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn trigger_with_precision(
        &mut self,
        precision: crate::x87::Precision,
        profiles: &mut [[u8; 0x650]],
        players: &mut impl Players,
        event: &str,
        argument: i32,
        current_hour: i32,
        mut world: Option<&mut dyn selection::Context>,
    ) -> Result<Option<crate::script_events::Event>, String> {
        self.runtime
            .trigger_named(event, argument, &mut |id, args| {
                dispatch(
                    precision,
                    profiles,
                    players,
                    &mut self.scores,
                    &mut self.twiddle_thumbs,
                    &mut self.globals,
                    &mut |event| self.bootstrap_events.push(event),
                    id,
                    args,
                    current_hour,
                    &mut world,
                )
            })
    }

    /// 0x4d7a80 uses scheduleEvent for all five bootstrap event names.
    /// Retain a returned delay until the host attaches the shared event list.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn bootstrap_event(
        &mut self,
        precision: crate::x87::Precision,
        profiles: &mut [[u8; 0x650]],
        players: &mut impl Players,
        event: &str,
        argument: i32,
        current_hour: i32,
        world: Option<&mut dyn selection::Context>,
    ) -> Result<(), String> {
        if let Some(event) = self.trigger_with_precision(
            precision,
            profiles,
            players,
            event,
            argument,
            current_hour,
            world,
        )? {
            self.bootstrap_events.push(event);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bootstrap_initializers_precede_bodies_score_gets_zero_and_delays_survive() {
        let mut script = AiScript::new().unwrap();
        let mut manager = crate::player_manager::Manager::initialize([0; 40]);
        manager.players.push(crate::player_manager::Player {
            reference: 17,
            bytes: vec![0; 0x2400],
            auxiliaries: vec![],
        });
        let mut profiles = [[0; 0x650]; 10];
        profiles[3][..4].copy_from_slice(&17u32.to_le_bytes());
        profiles[3][4] = 1;
        let source = br#"
            trace=0; delayed=0
            function EVENTINITIALISE_LoadHseKeepingTimetable(a) trace=trace*10+1; first=a end
            function EVENT_LoadHseKeepingTimetable(a) trace=trace*10+2 end
            function EVENTINITIALISE_LoadBuyBlockTimetable(a) trace=trace*10+3; MissingFunction() end
            function EVENT_LoadBuyBlockTimetable(a) trace=trace*10+4 end
            function EVENTINITIALISE_LoadDifficultyVariables(a) trace=trace*10+5 end
            function EVENT_LoadDifficultyVariables(a) trace=trace*10+6; AiChars[99]:SetMoney(2) end
            function EVENTINITIALISE_LoadBuildTimes(a) trace=trace*10+7 end
            function EVENT_LoadBuildTimes(a) trace=trace*10+8; delayed=delayed+1; if delayed==1 then return 2 end end
            function EVENTINITIALISE_LoadScoreData(a) trace=trace*10+9; score_initial=a end
            function EVENT_LoadScoreData(a) score_argument=a end
        "#;
        script
            .initialize(
                &mut Initialization::<64> {
                    precision: crate::x87::Precision::Pc64,
                    profiles: &mut profiles,
                    manager: &mut manager,
                    category_counts: &mut [0; 52 * 45],
                    chains: &std::array::from_fn(|_| vec![]),
                    buildings: &[],
                    businesses: &mut [],
                    catalog: &crate::business_pool::BusinessCatalog::from_rows([[0; 116]; 45]),
                    ownership: &crate::ai_ownership::Storage::default(),
                    products: &[[[0; 2]; 6]; 45],
                    planner: None,
                    difficulty: 0,
                    current_hour: 0,
                    count_tick: None,
                },
                source,
                None,
            )
            .unwrap();
        assert_eq!(script.runtime.number("trace").unwrap(), Some(123456789.));
        assert_eq!(script.runtime.number("first").unwrap(), Some(3.));
        assert_eq!(script.runtime.number("score_initial").unwrap(), Some(0.));
        assert_eq!(script.runtime.number("score_argument").unwrap(), Some(0.));
        let mut level = Runtime::new().unwrap();
        let mut events = crate::script_events::Events::default();
        for _ in 0..2 {
            level
                .tick_events_with_ai(
                    &mut events,
                    &mut |_, _, _| Err("unexpected level event".into()),
                    &mut script.event_host(&mut profiles, &mut manager.players, 0),
                )
                .unwrap();
        }
        assert!(events.pending().is_empty());
        assert_eq!(script.runtime.number("delayed").unwrap(), Some(2.));
        assert_eq!(script.runtime.number("trace").unwrap(), Some(1234567898.));
    }
}
