#!/usr/bin/env bash
# Headless settlement benchmarks (no window). Run from the repository root
# after `cargo build --release -p demo`. Writes JSON reports to
# docs/settlement/bench/ and a log alongside, then records a short
# scenario and verifies its replay.
#
#   bash docs/settlement/run-benchmarks.sh            # the full set (~25 min)
#   SECS=60 bash docs/settlement/run-benchmarks.sh    # shorter paced runs
#
# Every run has a player asking someone a free-text question every 8 real
# seconds (7.5 a minute: more than the 6-a-minute dialogue allowance) so
# the reasoning budget is exercised. The village fire is started 20 s in
# (it is otherwise on day 2); the synthetic towns' fire is at noon on day 1.
set -u
SECS=${SECS:-300}
FAST=${FAST:-60}
OUT=docs/settlement/bench
BIN=./target/release/demo.exe
[ -x "$BIN" ] || BIN=./target/release/demo
mkdir -p "$OUT"
run() {
  local name=$1; shift
  echo "== $name: $*" | tee -a "$OUT/log.txt"
  "$BIN" --settlement-headless --seed 7 --settlement-chatter 8 "$@" --settlement-bench-out "$OUT/$name.json" > "$OUT/$name.txt" 2>&1
  echo "   exit $?" | tee -a "$OUT/log.txt"
}
date | tee "$OUT/log.txt"
run village-28-paced            --settlement-population 24   --settlement-provider mock --settlement-fire-at 20 --settlement-bench-seconds "$SECS"
run synthetic-240-paced         --settlement-population 240  --settlement-provider mock --settlement-bench-seconds "$SECS"
run synthetic-2400-paced        --settlement-population 2400 --settlement-provider mock --settlement-bench-seconds "$SECS"
run village-28-delayed-mock     --settlement-population 24   --settlement-provider mock --settlement-mock-latency 6000 --settlement-fire-at 20 --settlement-bench-seconds 180
run village-28-no-reasoning     --settlement-population 24   --settlement-provider off  --settlement-fire-at 20 --settlement-bench-seconds 180
run village-28-fast             --settlement-population 24   --settlement-provider mock --settlement-fire-at 5 --settlement-bench-seconds "$FAST" --settlement-bench-fast
run synthetic-240-fast          --settlement-population 240  --settlement-provider mock --settlement-bench-seconds "$FAST" --settlement-bench-fast
run synthetic-2400-fast         --settlement-population 2400 --settlement-provider mock --settlement-bench-seconds "$FAST" --settlement-bench-fast
date | tee -a "$OUT/log.txt"

# A short recorded scenario: the false accusation, a simulated day in
# about 2.5 minutes (240 real s per simulated day), mock reasoning, the
# fire early. Then a replay check of the recording (no provider).
REC=docs/settlement/recordings
mkdir -p "$REC"
echo "== recording" | tee -a "$OUT/log.txt"
"$BIN" --settlement-headless --seed 7 --settlement-case false-accusation --settlement-day-seconds 240 --settlement-fire-at 10 --settlement-chatter 10 \
  --settlement-bench-seconds 150 --settlement-data target/settlement/recording --settlement-bench-out "$OUT/recording-run.json" > "$OUT/recording-run.txt" 2>&1
SESSION=$(ls -t target/settlement/recording/bench/*.sqlite | head -1)
# (The runner folds SQLite's write-ahead log into the file when it ends,
# so the .sqlite file alone is the whole recording.)
cp "$SESSION" "$REC/false-accusation-day1.sqlite"
"$BIN" --settlement-headless --settlement-replay "$REC/false-accusation-day1.sqlite" > "$OUT/recording-replay.txt" 2>&1
echo "   replay exit $?" | tee -a "$OUT/log.txt"
