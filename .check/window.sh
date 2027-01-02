F=~/.cargo/bin/ferrobeat; mkdir -p shots; export PATH=$PATH:/opt/homebrew/bin
W=$(osascript -e 'tell application "Finder" to get item 3 of (get bounds of window of desktop)'); echo "WIDTH $W"
shot() { screencapture -x shots/$1.png; sips -s format jpeg -s formatOptions 50 -Z 1400 shots/$1.png --out shots/$1.jpg >/dev/null; echo "SHOT $1"; base64 -i shots/$1.jpg | fold -w 4000 | sed 's/^/B64 /'; }
key() { osascript -e "tell application \"System Events\" to $1" 2>&1; }
click() { cliclick c:$(($1*W/1400)),$(($2*W/1400)); sleep 1; }
alive() { kill -0 $P 2>/dev/null && echo "RESULT $1: still open" || echo "RESULT $1: closed"; }
cp .check/plugin.fbeat /tmp/plugin.fbeat
$F /tmp/plugin.fbeat > log.txt 2>&1 & P=$!
sleep 10; click 395 289; sleep 3; shot 1-plugin
key 'keystroke "o" using command down'; sleep 3; shot 2-open; key 'key code 53'; sleep 1
kill $P; sleep 1
cp .check/house.fbeat /tmp/house.fbeat; $F /tmp/house.fbeat >> log.txt 2>&1 & P=$!
sleep 9; click 228 118; shot 3-menu; click 265 184; sleep 1; shot 4-ai
click 315 598; click 345 598; sleep 1; shot 5-dirty
key 'keystroke "q" using command down'; sleep 2; shot 6-asked; alive "quit with changes"
key 'key code 53'; sleep 1
osascript -e 'tell application "System Events" to tell process "Ferrobeat" to get name of windows' 2>&1
kill $P; grep -v assertion log.txt | head -20
