#!/usr/bin/env bash

set -ue

ASSUMEYES="n"
FROMDAEMON="n"

while [[ "$#" -gt 0 ]]; do
    case $1 in
        --yes) ASSUMEYES="y";;
        --from-daemon) FROMDAEMON="y";;
        *)
            echo "Unknown parameter: $1"
            exit 1
            ;;
    esac
    shift
done

[[ $ASSUMEYES == "y" ]] || read -r -p "Are you sure you want to stop and uninstall Krtek? (y/n) "
if [[ $ASSUMEYES == "y" || "$REPLY" =~ [Yy]$ ]]; then
    echo "Uninstalling Krtek ..."
else
    echo "Aborting uninstall"
    exit 0
fi

echo "Stopping GUI process ..."
sudo pkill -x "Krtek" || echo "No GUI process found"

echo "Stopping and unloading krtek-daemon system daemon ..."
DAEMON_PLIST_PATH="/Library/LaunchDaemons/io.github.alexindigo.krtek.daemon.plist"
sudo launchctl unload -w "$DAEMON_PLIST_PATH"
sudo rm -f "$DAEMON_PLIST_PATH"

if [[ $FROMDAEMON == "n" ]]; then
    echo "Resetting firewall"
    sudo /Applications/Krtek.app/Contents/Resources/krtek-setup reset-firewall || echo "Failed to reset firewall"
    echo "Removing device from account"
    sudo /Applications/Krtek.app/Contents/Resources/krtek-setup remove-device || echo "Failed to remove device from account"
fi

echo "Removing zsh shell completion symlink ..."
sudo rm -f /usr/local/share/zsh/site-functions/_krtek

echo "Removing fish shell completion symlink ..."

sudo rm -f "/opt/homebrew/share/fish/vendor_completions.d/krtek.fish"
sudo rm -f "/usr/local/share/fish/vendor_completions.d/krtek.fish"

echo "Removing nushell completion symlink ..."
sudo rm -f "/usr/local/share/nushell/vendor/autoload/krtek.nu"

echo "Removing CLI symlinks from /usr/local/bin/ ..."
sudo rm -f /usr/local/bin/krtek /usr/local/bin/krtek-problem-report

echo "Removing app from /Applications ..."
sudo rm -rf /Applications/Krtek.app
sudo pkgutil --forget io.github.alexindigo.krtek || true

echo "Removing login item ..."
osascript -e 'tell application "System Events" to delete login item "Krtek"' 2>/dev/null || true

[[ $ASSUMEYES == "y" ]] || read -r -p "Do you want to delete the log and cache files the app has created? (y/n) "
if [[ $ASSUMEYES == "y" || "$REPLY" =~ [Yy]$ ]]; then
    sudo rm -rf /var/log/krtek /var/root/Library/Caches/krtek /Library/Caches/krtek
    for user in /Users/*; do
        user_log_dir="$user/Library/Logs/Krtek"
        if [[ -d "$user_log_dir" ]]; then
            echo "Deleting GUI logs at $user_log_dir"
            sudo rm -rf "$user_log_dir"
        fi
    done
fi

[[ $ASSUMEYES == "y" ]] || read -r -p "Do you want to delete the Krtek settings? (y/n) "
if [[ $ASSUMEYES == "y" || "$REPLY" =~ [Yy]$ ]]; then
    sudo rm -rf /etc/krtek
    for user in /Users/*; do
        user_settings_dir="$user/Library/Application Support/Krtek"
        if [[ -d "$user_settings_dir" ]]; then
            echo "Deleting GUI settings at $user_settings_dir"
            sudo rm -rf "$user_settings_dir"
        fi
    done
fi

# When run from a non-standard directory, like when detecting that the app bundle is gone,
# we must also delete the uninstall script itself
rm -f "$0" || true
