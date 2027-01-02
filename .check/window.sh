F=~/.cargo/bin/ferrobeat; mkdir -p shots; export PATH=$PATH:/opt/homebrew/bin
W=$(osascript -e 'tell application "Finder" to get item 3 of (get bounds of window of desktop)'); echo "RESULT width $W"
if [ $W = 1024 ]; then PLUG="395 289"; STEP="315 598"; else PLUG="372 155"; STEP="347 507"; fi
shot() { screencapture -x shots/$1.png; sips -s format jpeg -s formatOptions 50 -Z 1400 shots/$1.png --out shots/$1.jpg >/dev/null; echo "SHOT $1"; base64 -i shots/$1.jpg | fold -w 4000 | sed 's/^/B64 /'; }
key() { osascript -e "tell application \"System Events\" to $1" 2>&1; sleep 4; }
click() { cliclick c:$(($1*W/1400)),$(($2*W/1400)); sleep 2; }
alive() { kill -0 $P 2>/dev/null && echo "RESULT $1: still open" || echo "RESULT $1: closed"; }
gh release download -R surge-synthesizer/releases-xt -p '*macOS*' -D sx; ls -la sx
for d in sx/*.dmg; do [ -e "$d" ] && yes | hdiutil attach -nobrowse -mountpoint /tmp/sx "$d" | tail -1; done
for p in sx/*.pkg /tmp/sx/*.pkg; do [ -e "$p" ] && sudo installer -pkg "$p" -target / | tail -2; done
ls -d /Library/Audio/Plug-Ins/VST3/* | sed 's/^/RESULT /'
cp .check/house.fbeat /tmp/; cp .check/plugin.fbeat /tmp/nekobi.fbeat
sed 's#"Nekobi"#"Surge XT"#; s#/usr/lib/vst3/Nekobi.vst3#/Library/Audio/Plug-Ins/VST3/Surge XT.vst3#' .check/plugin.fbeat > /tmp/surge.fbeat
$F --render /tmp/surge.fbeat /tmp/surge.wav 2>&1 | grep -v assert | sed 's/^/RESULT /'; python3 .check/levels.py /tmp/surge.wav | sed 's/^/RESULT /'
for s in surge nekobi; do
  $F /tmp/$s.fbeat > log.txt 2>&1 & P=$!
  sleep 12; click $PLUG; sleep 5; shot $s-1
  key 'keystroke " "'; shot $s-2; alive $s
  kill $P; sleep 1; grep -v assertion log.txt | head -8 | sed 's/^/LOG /'
done
$F /tmp/house.fbeat > log.txt 2>&1 & P=$!
sleep 9; click $STEP; sleep 2; key 'keystroke "q" using command down'; shot z-asked; alive "quit with changes"; kill $P
