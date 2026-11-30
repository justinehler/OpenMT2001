set -u
cargo test --locked --features lua4 --lib network::commands 2>&1 | grep -E "running [0-9]|test result|FAILED|panicked|^error|authority_drops" | head -20
cargo build --locked --release -p openmt-game --features native --bin game 2>&1 | grep -E "^error|Finished" | head
G=${CARGO_TARGET_DIR:-target}/release/game
OUT=$(mktemp -d)
P="--fixtures --dialogs last --auctions pass"
A=tools/mp-soak-actions
soak() {
  name=$1; shift
  echo "== soak $name"
  timeout 900 tools/mp-soak $G --out $OUT/$name "$@" -- $P 2>&1 | tail -14
  echo "exit ${PIPESTATUS[0]}; dropped-as-unquotable lines: $(cat $OUT/$name/* 2>/dev/null | grep -c 'matches no quote')"
}
soak churn --days 2 --pace-ms 2 --delay-ms 100 --jitter-ms 80 --host-actions $A/quote-churn-host.txt --client-actions 1:$A/quote-churn-client.txt
soak churn-ai --days 2 --ai 2 --pace-ms 2 --delay-ms 250 --jitter-ms 150 --host-actions $A/quote-churn-host.txt --client-actions 1:$A/quote-churn-client.txt
soak daily --days 2 --ai 0 --pace-ms 2 --delay-ms 100 --jitter-ms 80 --host-actions $A/daily-profit-host.txt --client-actions 1:$A/daily-profit-client.txt
echo "== hostile"
timeout 1500 tools/mp-hostile $G --out $OUT/hostile --stage city --cases none,quote-max,quote-max-one,construction-floats,indices 2>&1 | cut -c1-700
echo "dropped-as-unquotable lines: $(grep -rh 'matches no quote' $OUT/hostile | wc -l)"
rm -rf $OUT
