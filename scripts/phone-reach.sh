#!/usr/bin/env bash
# Can the owner's phone reach this computer? The phone signs by fetching the
# request from a one-shot server the CLI opens on this computer's local
# address, so it must be able to open a connection to it (docs/PHONE_SESSION.md).
# This checks that before an owner command waits for a phone that cannot come.
#
#   scripts/phone-reach.sh               any phone: open the printed address in the phone's browser
#   scripts/phone-reach.sh --adb         an Android phone on USB with debugging on: checked from the phone
#   scripts/phone-reach.sh --self-test   this script's own check, on this computer alone
#   ... --listen <ip>                    the address to test, when the one picked is not the right one
#
# It prints the address to give the CLI (`--listen <ip>:0`), warns about what
# commonly stands in the way (a VPN tunnelling everything, an address the phone
# refuses), serves one page on a random port for at most two minutes, and says
# whether the phone came. Nothing else is opened; nothing is sent anywhere.
set -euo pipefail

mode=manual
want_ip=""
while [ $# -gt 0 ]; do
    case "$1" in
        --adb) mode=adb ;;
        --self-test) mode=self ;;
        --listen) want_ip="${2:?--listen needs an address}"; shift ;;
        -h|--help) sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "unknown argument: $1 (see --help)"; exit 2 ;;
    esac
    shift
done
command -v python3 >/dev/null || { echo "python3 is needed"; exit 2; }

# The address of the interface that carries the default route, not a tunnel's.
lan_ip() {
    if [ "$(uname)" = Darwin ]; then
        local ifc
        ifc=$(route -n get default 2>/dev/null | awk '/interface:/{print $2}')
        case "$ifc" in utun*|ppp*|ipsec*|"") ifc=en0 ;; esac
        ipconfig getifaddr "$ifc" 2>/dev/null || true
    else
        local dev
        dev=$(ip -4 route show default 2>/dev/null | awk '{for (i=1;i<NF;i++) if ($i=="dev") print $(i+1)}' | grep -vE '^(tun|wg|tailscale|ppp)' | head -1)
        [ -n "$dev" ] && ip -4 addr show dev "$dev" | awk '/inet /{sub("/.*","",$2); print $2; exit}'
    fi
}

# A VPN that routes everything through its tunnel (0/1 and 128/1, or a default via tun/wg).
full_tunnel() {
    if [ "$(uname)" = Darwin ]; then
        netstat -rn -f inet 2>/dev/null | awk '($1=="0/1"||$1=="128.0/1") && $NF ~ /^(utun|ppp|ipsec)/{print $NF}' | sort -u | paste -sd ' ' -
    else
        ip -4 route show 2>/dev/null | awk '($1=="0.0.0.0/1"||$1=="128.0.0.0/1"||$1=="default") && /dev (tun|wg|tailscale|ppp)/{for (i=1;i<NF;i++) if ($i=="dev") print $(i+1)}' | sort -u | paste -sd ' ' -
    fi
}

# The phone accepts a session only on a private or link-local address
# (is_local_host in mobile/owner-core/src/request.rs), and refuses its own loopback.
phone_accepts() {
    python3 -I -c 'import ipaddress,sys
a=ipaddress.ip_address(sys.argv[1])
nets=[ipaddress.ip_network(n) for n in ("10.0.0.0/8","172.16.0.0/12","192.168.0.0/16","169.254.0.0/16")]
sys.exit(0 if a.version==4 and any(a in n for n in nets) else 1)' "$1"
}

ip="${want_ip:-$(lan_ip)}"
[ -n "$ip" ] || { echo "FAIL: this computer has no address on a local network (Wi-Fi or Ethernet). Join the phone's network first."; exit 1; }
echo "this computer: $ip   (owner commands: --listen $ip:0)"
if ! phone_accepts "$ip"; then
    echo "FAIL: the phone refuses a session on $ip: it is not a private or link-local address. Pass --listen with the Wi-Fi or Ethernet address."
    exit 1
fi
tun=$(full_tunnel)
if [ -n "$tun" ]; then
    echo "NOTE: a VPN routes all traffic through $tun. Some drop connections from the local network:"
    echo "      if the check below fails with the phone unlocked, allow local network access in the VPN or disconnect it."
fi

token=$(python3 -I -c 'import secrets; print(secrets.token_hex(3))')
dir=$(mktemp -d)
trap 'kill "${srv:-0}" 2>/dev/null; rm -rf "$dir"' EXIT
# One page at /<token>, any other path 404; the port and each visitor go to files in $dir.
python3 -I - "$ip" "$token" "$dir" <<'PY' &
import http.server, sys, os
ip, token, d = sys.argv[1], sys.argv[2], sys.argv[3]
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        ok = self.path == "/" + token
        body = (b"agent-keys: this phone reaches the computer. You can close this page.\n" if ok else b"not here\n")
        self.send_response(200 if ok else 404)
        self.send_header("Content-Type", "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
        if ok:
            open(os.path.join(d, "came"), "a").write(self.client_address[0] + "\n")
    def log_message(self, *a): pass
s = http.server.HTTPServer((ip, 0), H)
open(os.path.join(d, "port"), "w").write(str(s.server_address[1]))
s.timeout = 1
for _ in range(130):
    s.handle_request()
PY
srv=$!
disown "$srv" 2>/dev/null || true
for _ in $(seq 1 50); do [ -s "$dir/port" ] && break; sleep 0.1; done
[ -s "$dir/port" ] || { echo "FAIL: could not open a server on $ip"; exit 1; }
port=$(cat "$dir/port")
url="http://$ip:$port/$token"

case "$mode" in
    self)
        python3 -I -c 'import sys,urllib.request,urllib.error
assert urllib.request.urlopen(sys.argv[1], timeout=5).status == 200
try:
    urllib.request.urlopen(sys.argv[1] + "x", timeout=5); sys.exit("a wrong path was served")
except urllib.error.HTTPError as e:
    assert e.code == 404' "$url"
        [ -s "$dir/came" ] || { echo "FAIL: the page was served but the visit was not recorded"; exit 1; }
        echo "OK: self-test: the page answers at $ip, a wrong path does not"
        ;;
    adb)
        adb=$(command -v adb || echo "${ANDROID_HOME:-/opt/homebrew/share/android-commandlinetools}/platform-tools/adb")
        [ -x "$adb" ] || { echo "FAIL: adb not found (set ANDROID_HOME, or use the browser check without --adb)"; exit 1; }
        n=$("$adb" devices | grep -c 'device$' || true)
        [ "$n" = 1 ] || { echo "FAIL: $n Android phones with USB debugging are attached; attach exactly one"; exit 1; }
        # A dozing or locked Android keeps its Wi-Fi saving power and drops
        # local traffic: wake the screen, and try for a while
        if "$adb" shell dumpsys power 2>/dev/null | grep -q 'mWakefulness=\(Asleep\|Dozing\)'; then
            echo "the phone was asleep: waking its screen (unlock it: a locked phone may still drop local traffic)"
            "$adb" shell input keyevent KEYCODE_WAKEUP >/dev/null 2>&1 || true
            sleep 4
        fi
        phone=$("$adb" shell ip -4 addr show wlan0 2>/dev/null | awk '/inet /{sub("/.*","",$2); print $2; exit}' || true)
        echo "the phone's Wi-Fi: ${phone:-none (Wi-Fi off or not joined)}"
        for _ in 1 2 3 4; do
            "$adb" shell "printf 'GET /$token HTTP/1.0\r\n\r\n' | toybox nc -w 5 $ip $port" >/dev/null 2>&1 || true
            sleep 0.5
            [ -s "$dir/came" ] && break
            sleep 3
        done
        # Which way is blocked: this computer reaching the phone tells a one-way block from no link at all
        if [ ! -s "$dir/came" ] && [ -n "$phone" ]; then
            locked=$("$adb" shell dumpsys window 2>/dev/null | grep -cE 'mDreamingLockscreen=true|isStatusBarKeyguard=true|mShowingLockscreen=true' || true)
            [ "${locked:-0}" != 0 ] && echo "the phone is locked: unlock it and keep its screen on, then run this again"
            if ping -c 2 "$phone" >/dev/null 2>&1; then
                echo "this computer reaches the phone, the phone does not reach this computer: a locked or sleeping phone, or something on this computer that drops connections coming in"
            else
                echo "neither side reaches the other: a sleeping phone, not the same network, or a network that keeps its devices apart"
            fi
        fi
        ;;
    manual)
        echo "On the phone, open this address in its browser (same network as this computer), within two minutes:"
        echo
        echo "    $url"
        echo
        for _ in $(seq 1 120); do [ -s "$dir/came" ] && break; sleep 1; done
        ;;
esac

if [ "$mode" != self ]; then
    if [ -s "$dir/came" ]; then
        echo "OK: the phone at $(head -1 "$dir/came") reached this computer at $ip."
    else
        echo "BLOCKED: no phone reached $ip. Check, in this order (docs/PHONE_SESSION.md):"
        echo "  - the phone is unlocked, with its screen on;"
        echo "  - the phone is on the same Wi-Fi as this computer (not a guest network, not mobile data);"
        [ -n "$tun" ] && echo "  - the VPN on this computer ($tun) allows the local network, or is off;"
        echo "  - no VPN on the phone; the firewall of this computer lets the connection in."
        exit 1
    fi
fi
