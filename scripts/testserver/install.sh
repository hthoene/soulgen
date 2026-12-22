#!/usr/bin/env bash
# Runs as root on the test server from the folder `scripts/deploy-testserver.sh` unpacked: sets
# the server up on the first run (user, folder, first settings, systemd unit), installs the new
# programs and restarts the service. Settings the server folder already has are kept.
# Never touches SSH or the firewall.
set -euo pipefail
stage=$(cd "$(dirname "$0")" && pwd)
dir=/opt/soulshale

id soulshale >/dev/null 2>&1 ||
    useradd --system --home-dir "$dir" --shell /usr/sbin/nologin soulshale
install -d -o soulshale -g soulshale "$dir" "$dir/plugins"
cd "$dir"

first() { # <file>: writes stdin to the file unless it exists
    [[ -e $1 ]] || { cat > "$1"; chown soulshale:soulshale "$1"; }
}
first eula.txt <<< "eula=true"
first server.properties <<'EOF'
motd=SoulGen test server
level-seed=soulgen
online-mode=true
server-port=25565
EOF
# Anvil so region files can be fetched for soulgen-render; Bedrock on its default port 19132.
first soulshale.toml <<'EOF'
profile = "balanced"

[storage]
world-format = "anvil"

[admin]
control-socket = "control.sock"

[bedrock]
enabled = true
EOF
# The Overworld generates with SoulGen (stored in a world when it is created).
grep -q '^\[worlds\."minecraft:overworld"\.generation\]' soulshale.toml ||
    printf '\n[worlds."minecraft:overworld".generation]\ngenerator = "plugin:soulgen"\n' \
        >> soulshale.toml

# Replace by rename, so the running server keeps its open files until the restart.
put() { # <source> <target>
    install -o soulshale -g soulshale "$1" "$2.new"
    mv -f "$2.new" "$2"
}
# A plugin's config.toml follows the settings it ships (config.shipped.toml, kept beside it):
# replaced while it is still the previously shipped one (or none was recorded), otherwise only
# the values still at the previously shipped default change.
update_config() { # <plugin-id>
    local new=$stage/plugins/$1/config.shipped.toml old=plugins/$1/config.shipped.toml
    local cur=plugins/$1/config.toml
    [[ -e $new && -e $cur ]] || return 0
    if [[ ! -e $old ]] || cmp -s "$old" "$cur"; then
        put "$new" "$cur"
        return
    fi
    awk -F ' = ' 'FILENAME == ARGV[1] { if (/^[a-z-]+ = /) was[$1] = $2; next }
        FILENAME == ARGV[2] { if (/^[a-z-]+ = /) now[$1] = $2; next }
        /^[a-z-]+ = / && ($1 in was) && ($1 in now) && $2 == was[$1] { print $1 " = " now[$1]; next }
        { print }' "$old" "$new" "$cur" > "$cur.merged"
    put "$cur.merged" "$cur"
    rm -f "$cur.merged"
}

# Removes the plugin's release packages, which would load it a second time beside its folder.
remove_packages() { # <plugin-id>
    case $1 in
        soulshale-*) rm -fv plugins/soulshale-[0-9]*-"${1#soulshale-}".soul ;;
        *) rm -fv plugins/"$1"-[0-9]*.soul ;;
    esac
}

put "$stage/soulshale" soulshale
for plugin in "$stage"/plugins/*/; do
    id=$(basename "$plugin")
    # Also the plugin's data folder: it writes its config.toml there.
    install -d -o soulshale -g soulshale "plugins/$id"
    update_config "$id"
    for file in "$plugin"*; do
        put "$file" "plugins/$id/$(basename "$file")"
    done
    remove_packages "$id"
done
put "$stage/control.py" control.py

install -m 644 "$stage/soulshale.service" /etc/systemd/system/soulshale.service
systemctl daemon-reload
systemctl enable -q soulshale
systemctl restart soulshale
python3 control.py control.sock ready 300
