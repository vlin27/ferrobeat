export PATH=$PATH:/opt/homebrew/bin; mkdir -p shots
W=$(osascript -e 'tell application "Finder" to get item 3 of (get bounds of window of desktop)'); echo "RESULT width $W $(sw_vers -productVersion) $(uname -m)"
if [ $W = 1024 ]; then OPT="228 118"; AI="265 184"; else OPT="295 63"; AI="310 99"; fi
K=$1; system_profiler SPAudioDataType | sed "s/^/RESULT /"
shot() { set -- $K-$1; screencapture -x shots/$1.png; sips -s format jpeg -s formatOptions 50 -Z 1400 shots/$1.png --out shots/$1.jpg >/dev/null; echo "SHOT $1"; base64 -i shots/$1.jpg | fold -w 4000 | sed 's/^/B64 /'; }
key() { osascript -e "tell application \"System Events\" to $1" 2>&1; sleep 3; }
click() { cliclick c:$(($1*W/1400)),$(($2*W/1400)); sleep 2; }
ditto -x -k dl/*.zip /Applications; A=/Applications/Ferrobeat.app
rm -rf $A; ditto -x -k dl/*.zip /Applications; open $A; sleep 12; shot 1-start; if [ $K = headset ]; then [ $W = 1024 ] && click 640 400 || click 656 286; sleep 6; fi; key 'keystroke " "'; shot 2-playing; key 'keystroke " "'
echo "RESULT $(ps -axo args | grep '[M]acOS/ferrobeat')"
click $OPT; click $AI; shot 3-ai
$A/Contents/MacOS/ferrobeat --render .check/house.fbeat h.wav && ls -la h.wav | sed 's/^/RESULT /'
key 'keystroke "q" using command down'; pgrep -f MacOS/ferrobeat && echo "RESULT still open" || echo "RESULT closed"
# As a browser marks a download.
xattr -w com.apple.quarantine "0083;$(printf %x $(date +%s));Safari;$(uuidgen)" $A
echo "RESULT spctl $(spctl -a -vv $A 2>&1 | tr '\n' ' ')"
open $A & sleep 8; shot 4-warning; click 700 524; open 'x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Security'; sleep 6; shot 5-settings
