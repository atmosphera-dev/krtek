#!/usr/bin/env bash
set -eu

function remove_logs_and_cache {
  rm -r --interactive=never /var/log/krtek/ || \
    echo "Failed to remove krtek logs"
  rm -r --interactive=never /var/cache/krtek/ || \
    echo "Failed to remove krtek cache"
}

function get_home_dirs {
  if [[ -f "/etc/passwd" ]] && command -v cut > /dev/null; then
      cut -d: -f6 /etc/passwd
  fi
}

# Electron only: begin
function clear_gpu_cache {
  local home_dirs
  home_dirs=$(get_home_dirs)

  for home_dir in $home_dirs; do
      local gpu_cache_dir="$home_dir/.config/Krtek/GPUCache"
      if [[ -d "$gpu_cache_dir" ]]; then
          echo "Clearing GPU cache in $gpu_cache_dir"
          rm -r --interactive=never "$gpu_cache_dir" || \
              echo "Failed to clear GPU cache"
      fi
  done
}
# Electron only: end

function remove_config {
  rm -r --interactive=never /etc/krtek || \
    echo "Failed to remove krtek config"

  # Remove app settings and auto-launcher for all users. This doesn't respect XDG_CONFIG_HOME due
  # to the complexity required.
  local home_dirs
  home_dirs=$(get_home_dirs)
  for home_dir in $home_dirs; do
      local krtek_dir="$home_dir/.config/Krtek"
      if [[ -d "$krtek_dir" ]]; then
          echo "Removing krtek app settings from $krtek_dir"
          rm -r --interactive=never "$krtek_dir" || \
              echo "Failed to remove krtek app settings"
      fi

      local autostart_path="$home_dir/.config/autostart/io.github.alexindigo.krtek.desktop"
      # io.github.alexindigo.krtek.desktop can be both a file or a symlink.
      if [[ -f "$autostart_path" || -L "$autostart_path" ]]; then
          echo "Removing krtek app autostart file $autostart_path"
          rm --interactive=never "$autostart_path" || \
              echo "Failed to remove krtek autostart file"
      fi
  done
}

# checking what kind of an action is taking place
case $@ in
  # apt purge passes "purge"
  "purge")
    remove_logs_and_cache
    remove_config
    ;;
  # apt remove passes "remove"
  "remove")
    ;;
  # dnf remove passes a 0
  "0")
    remove_logs_and_cache
    remove_config
    ;;
esac

# Electron only: begin
# Different electron versions can have incompatible GPU caches. Clearing it on upgrades makes sure
# the same cache is not used across versions.
clear_gpu_cache

# Remove apparmor profile
if apparmor_parser -R /etc/apparmor.d/krtek &>/dev/null; then
    echo "Removing apparmor profile"
    rm -f /etc/apparmor.d/krtek || echo "Failed to delete apparmor profile"
fi
# Electron only: end
