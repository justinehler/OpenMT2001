//! Native Player.GetMoney/GetWorth aliases over the active player's live cash.
use crate::{business_binding, economy::PlayerAccount, lua4::Runtime};

pub(super) fn register(vm: &mut Runtime) -> Result<(), String> {
    // Both names at4db378/4db391 use the same callback4daa90.
    // The callback reads no Lua arguments, including a colon-call receiver.
    vm.register_coerced("C_PlayerGetMoney", 750, "")?;
    vm.execute(
        "Player bindings",
        b"Player={GetMoney=C_PlayerGetMoney,GetWorth=C_PlayerGetMoney}",
        &mut |_, _| Err("unexpected Player registration callback".into()),
    )
}

pub(super) fn money(
    current: Option<u32>,
    players: &[Option<business_binding::Player>],
    accounts: &[PlayerAccount],
) -> Result<f64, String> {
    //4daa90 reads float [86cfc0+4]. Typed accounts own that cash between
    // manager callbacks; player startup money and empire metrics are separate.
    let current = current.ok_or("Player.GetMoney requires the current player")?;
    let slot = players
        .iter()
        .position(|player| player.is_some_and(|player| player.identity == current))
        .ok_or("Player.GetMoney current player is absent from the roster")?;
    accounts
        .get(slot)
        .map(|account| f64::from(account.cash))
        .ok_or_else(|| "Player.GetMoney current account is absent".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_aliases_read_live_cash_after_mutations_and_current_player_changes() {
        let mut vm = Runtime::new().unwrap();
        register(&mut vm).unwrap();
        let players = [
            Some(business_binding::Player {
                identity: 0x1000,
                kind: 0,
            }),
            None,
            Some(business_binding::Player {
                identity: 0x3000,
                kind: 1,
            }),
        ];
        let account = |cash: f32| {
            let mut bytes = [0; 0x1b8];
            bytes[4..8].copy_from_slice(&cash.to_le_bytes());
            PlayerAccount::from_runtime(&bytes).unwrap()
        };
        let mut accounts = [account(123.75), account(999.), account(-42.5)];
        let mut observe = |current, accounts: &[PlayerAccount]| {
            vm.execute(
                "active player",
                b"cash=Player.GetMoney({},function() end); worth=Player:GetWorth(); aliases=(Player.GetMoney==Player.GetWorth)",
                &mut |id, _| {
                    assert_eq!(id, 750);
                    money(Some(current), &players, accounts).map(Some)
                },
            ).unwrap();
            let cash = vm.number("cash").unwrap();
            assert_eq!(vm.number("worth").unwrap(), cash);
            assert_eq!(vm.number("aliases").unwrap(), Some(1.));
            cash.unwrap()
        };
        assert_eq!(observe(0x1000, &accounts), 123.75);
        accounts[0].apply_script_money(
            200.,
            crate::economy::ScriptMoneyOperation::Set,
            crate::x87::Precision::Pc64,
        );
        assert_eq!(observe(0x1000, &accounts), 200.);
        assert_eq!(observe(0x3000, &accounts), -42.5);
        // Restore the saved native prefix through the production account decoder.
        let mut raw = [0; 0x1b8];
        accounts[0].write_runtime(&mut raw).unwrap();
        accounts[0].cash = 0.;
        accounts[0] = PlayerAccount::from_runtime(&raw).unwrap();
        assert_eq!(observe(0x1000, &accounts), 200.);
        assert!(money(None, &players, &accounts).is_err());
        assert!(money(Some(0x2000), &players, &accounts).is_err());
        assert!(money(Some(0x3000), &players, &accounts[..1]).is_err());
    }
}
