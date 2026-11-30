//! Reproducible external offers for local headless comparisons. This is a
//! fixture input, not an additional player-facing city control.
use crate::fresh_city::Session;
use openmt2001::{ai_messages::offers::producers, player_messages};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Offer {
    pub tick: u32,
    pub sender: u8,
    pub category: u32,
    pub amount: u32,
}
impl Offer {
    pub fn parse(text: &str) -> Result<Self, String> {
        let fields: Vec<_> = text.split(',').collect();
        if fields.len() != 4 {
            return Err("--incoming-offer needs TICK,PLAYER,CATEGORY,AMOUNT".into());
        }
        let values: Vec<u32> = fields
            .iter()
            .map(|s| s.parse::<u32>())
            .collect::<Result<_, _>>()
            .map_err(|_| "--incoming-offer fields must be unsigned whole numbers")?;
        if values[0] == 0 || values[1] >= 6 || values[2] >= 52 || values[3] > 100_000 {
            return Err(
                "--incoming-offer needs tick > 0, player 0..5, category 0..51 and amount 0..100000"
                    .into(),
            );
        }
        Ok(Self {
            tick: values[0],
            sender: values[1] as u8,
            category: values[2],
            amount: values[3],
        })
    }

    pub fn submit(&self, session: &mut Session<'_>) -> Result<(), String> {
        let current = session.roster.status.current_player;
        let owner = session.world.categories[self.category as usize][5];
        let sender = session
            .roster
            .manager
            .players
            .get(self.sender as usize)
            .ok_or("incoming offer sender leaves roster")?;
        if sender.reference == current || sender.bytes[0x10] == 0 {
            return Err("incoming offer sender must be an active rival".into());
        }
        if owner == 0
            || session
                .roster
                .manager
                .players
                .get(owner as usize - 1)
                .is_none_or(|p| p.reference != current)
        {
            return Err("incoming offer must target a property of the local human".into());
        }
        self.deliver(
            &mut session.roster.manager,
            current,
            &session.world.categories,
            &mut session.allocation_next,
        )
    }

    fn deliver(
        &self,
        manager: &mut openmt2001::player_manager::Manager,
        current: u32,
        categories: &[[u8; 380]],
        next: &mut u32,
    ) -> Result<(), String> {
        let args = producers::property(
            0x48a640,
            self.sender,
            self.category,
            (self.amount as f32).to_bits(),
            u32::MAX,
            categories,
        )?;
        let mut arena = player_messages::Arena { next: *next };
        let result = player_messages::produce(
            args,
            manager,
            &mut arena,
            current,
            [false, false],
            [0; 48],
            |_, _| Err("incoming offer unexpectedly left the local inbox".into()),
        );
        *next = arena.next;
        if result? {
            Ok(())
        } else {
            Err("incoming offer was not admitted".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_rival_offer_through_the_real_local_inbox() {
        use openmt2001::player_manager::{Manager, Player};
        let mut manager = Manager {
            bytes: [0; 40],
            players: (0..2)
                .map(|slot| {
                    let mut bytes = vec![0; 0x238];
                    bytes[0x10] = 1;
                    bytes[0x1bc] = slot;
                    bytes[12..16].copy_from_slice(&(77u32 + u32::from(slot)).to_le_bytes());
                    Player {
                        reference: 0x1000 + u32::from(slot) * 0x1000,
                        bytes,
                        auxiliaries: Vec::new(),
                    }
                })
                .collect(),
        };
        let mut categories = [[0; 380]; 52];
        categories[30][5] = 1;
        let offer = Offer::parse("10000,1,30,2000").unwrap();
        let mut next = 0x8000;
        offer
            .deliver(&mut manager, 0x1000, &categories, &mut next)
            .unwrap();
        assert_eq!(manager.players[0].auxiliaries.len(), 1);
        assert!(manager.players[1].auxiliaries.is_empty());
        let packet = &manager.players[0].auxiliaries[0].bytes;
        assert_eq!(u32::from_le_bytes(packet[4..8].try_into().unwrap()), 35);
        assert_eq!(&packet[20..22], &[1, 0]);
        assert_eq!(u32::from_le_bytes(packet[24..28].try_into().unwrap()), 30);
        assert_eq!(u32::from_le_bytes(packet[28..32].try_into().unwrap()), 2000);
        assert_eq!(u32::from_le_bytes(packet[40..44].try_into().unwrap()), 78);
        assert_eq!(categories[30][5], 1);
        assert_eq!(categories[30][0x6c], 0);
    }
    #[test]
    fn validates_external_offer_fields() {
        assert_eq!(
            Offer::parse("10000,1,30,2000").unwrap(),
            Offer {
                tick: 10000,
                sender: 1,
                category: 30,
                amount: 2000,
            }
        );
        for text in [
            "1,1,2",
            "0,1,2,3",
            "1,6,2,3",
            "1,1,52,3",
            "1,1,2,100001",
            "1,x,2,3",
        ] {
            assert!(Offer::parse(text).is_err(), "{text}");
        }
    }
}
