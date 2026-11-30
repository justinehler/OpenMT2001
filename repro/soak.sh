cat > /tmp/sample-report.$$.py <<'PY'
import sys,os
o=sys.argv[1]
names=sorted(os.listdir(o+'/host-shared'),key=lambda n:tuple(map(int,n[:-4].split('-'))))
bad=[]; both=0
for n in names:
    p=o+'/client1-shared/'+n
    if not os.path.exists(p): continue
    both+=1
    a=open(o+'/host-shared/'+n,'rb').read(); b=open(p,'rb').read()
    if a!=b:
        d=[i for i,(x,y) in enumerate(zip(a,b)) if x!=y]
        bad.append((n,len(d),len(a)-len(b),[(i//916,hex(i%916),a[i],b[i]) for i in d[:3]]))
ticks=sorted({int(n.split('-')[0]) for n in names})
print('captures compared',both,'hours',len(ticks),'last tick',ticks[-1],'differing',len(bad))
for s in bad: print(' (tick-tag, bytes, length delta, [(building, offset, host, client)])',s)
PY
G=${CARGO_TARGET_DIR:-target}/release/game
F=src/bin/frontend/intro/connected_start.rs
cp $F /tmp/fixed.$$.rs
run() {
  cargo build --locked --release -p openmt-game --features native --bin game 2>&1 | tail -1
  OUT=$(mktemp -d)
  tools/mp-soak $G --days 5 --target 20000 --delay-ms 100 --jitter-ms 80 --out $OUT \
    --host-actions repro/churn-host.txt --client-actions 1:repro/churn-client.txt \
    -- --fixtures --dialogs last --auctions pass 2>&1 | grep -v -e '^started' -e '^---' -e 'OpenMT'
  grep -h '"action":"demolish"' $OUT/host.log $OUT/client1.log | grep applied | head -8
  python3 /tmp/sample-report.$$.py $OUT
  rm -rf $OUT
}
echo "== WITHOUT the fix"
sed -i.bak 's/let own_demolitions = own_demolition_marks(session, current);/let own_demolitions: Vec<usize> = Vec::new();/' $F && rm $F.bak
grep -c 'let own_demolitions: Vec<usize> = Vec::new();' $F
run
echo "== WITH the fix"
cp /tmp/fixed.$$.rs $F; touch $F
run
rm -f /tmp/fixed.$$.rs /tmp/sample-report.$$.py
