F=~/.cargo/bin/ferrobeat; mkdir -p shots
shot() { screencapture -x shots/$1.png; sips -s format jpeg -s formatOptions 50 -Z 1400 shots/$1.png --out shots/$1.jpg >/dev/null; echo "SHOT $1"; base64 -i shots/$1.jpg | fold -w 4000 | sed 's/^/B64 /'; }
key() { osascript -e "tell application \"System Events\" to $1" 2>&1; }
cp .check/house.fbeat /tmp/house.fbeat
$F /tmp/house.fbeat > log.txt 2>&1 & P=$!
sleep 12; shot 1-open
key 'keystroke " "'; sleep 3; shot 2-playing; key 'keystroke " "'
key 'key code 122'; sleep 1; shot 3-help; key 'key code 53'
# Quit without changes must quit, with changes must ask.
key 'keystroke "n" using command down'; sleep 1; key 'keystroke "z" using command down'; sleep 1; shot 4-undone
key 'keystroke "q" using command down'; sleep 2; shot 5-quit
kill -0 $P && echo "still open" || echo "closed"
cat log.txt | head -30
