F=~/.cargo/bin/ferrobeat; mkdir -p shots; export PATH=$PATH:/opt/homebrew/bin
W=$(osascript -e 'tell application "Finder" to get item 3 of (get bounds of window of desktop)'); echo "RESULT width $W"
if [ $W = 1024 ]; then PLUG="395 289"; OPT="228 118"; AI="265 184"; STEP="315 598"; else PLUG="372 155"; OPT="295 63"; AI="310 99"; STEP="347 507"; fi
shot() { screencapture -x shots/$1.png; sips -s format jpeg -s formatOptions 50 -Z 1400 shots/$1.png --out shots/$1.jpg >/dev/null; echo "SHOT $1"; base64 -i shots/$1.jpg | fold -w 4000 | sed 's/^/B64 /'; }
key() { osascript -e "tell application \"System Events\" to $1" 2>&1; sleep 4; }
click() { cliclick c:$(($1*W/1400)),$(($2*W/1400)); sleep 2; }
alive() { kill -0 $P 2>/dev/null && echo "RESULT $1: still open" || echo "RESULT $1: closed"; }
cp .check/plugin.fbeat .check/house.fbeat /tmp/
$F /tmp/plugin.fbeat > log.txt 2>&1 & P=$!
sleep 10; click $PLUG; sleep 2; shot 1-plugin; sample $P 1 2>/dev/null | sed -n '/Call graph/,+25p' | cut -c1-150 | sed 's/^/STACK /'
key 'keystroke "w" using command down'; shot 2-plugin-closed; kill $P; sleep 1
$F /tmp/house.fbeat >> log.txt 2>&1 & P=$!
sleep 9; key 'keystroke "o" using command down'; shot 3-open; key 'key code 53'
click $STEP; click $OPT; click $AI; click 41 181; shot 4-ai
python3 .check/fb.py $F 2>&1 | tail -1
key 'keystroke "q" using command down'; shot 5-asked; alive "quit with changes"
kill $P; grep -v assertion log.txt | head -20 | sed 's/^/LOG /'
