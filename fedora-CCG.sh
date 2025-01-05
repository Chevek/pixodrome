#!/usr/bin/env bash

#===================================================================================
#
# FILE : fedora-GLF.sh
#
# USAGE : ./fedora-GLF.sh
#
# DESCRIPTION : Post installation script for Fedora Linux as a gaming/content creator station.
#
# BUGS: 
# GameMode Gnome Shell Extension is broken on Fedora 39 https://bugzilla.redhat.com/show_bug.cgi?id=2259979
# gamemode-1.8.1 is available https://bugzilla.redhat.com/show_bug.cgi?id=2253403
# NOTES: ---
# CONTRIBUTORS: Chevek, Cardiac
# CREATED: April 2024
# REVISION: Jun 2nd 2024
#
# LICENSE:
# Copyright (C) 2024 Yannick Defais aka Chevek, Cardiac
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as
# published by the Free Software Foundation, either version 3 of the
# License, or (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#===================================================================================

#===================================================================================
# TODO:
# - Split the script into installation logic and functions to handle those data.
# - Add Xbox Gamepad support (xpadneo ?)
# - Add translation support (gettext)
# - Add options to the script (VERBOSE...)
# - Add GUI
# - Add ZLUDA support ( https://github.com/vosen/ZLUDA ), if still relevant...
# - Add support for NVIDIA DynamicBoost cf. https://download.nvidia.com/XFree86/Linux-x86_64/565.57.01/README/dynamicboost.html
#   as of now, this is broken because 'nvidia-settings -q DynamicBoostSupport' return an error under Wayland
# - mesa-freeworld & rpmfusion: a warning about out of sync repositories.
# - fastestmirrors=true: Farchord reported it not always gives a good result. (can be really bad). Should investigate...
#===================================================================================

#===================================================================================
# CHANGELOG:
# - wupdmgr: replaced with GNOME Firmware
# - auto-update
# - helper with log file on the cloud

# Set shell options
#FIXME: WIP remove this set -e and manage error for each cammand call
#set -e

# LACT URLs
LACT_F39="https://github.com/ilya-zlobintsev/LACT/releases/download/v0.6.0/lact-libadwaita-0.6.0-0.x86_64.fedora-39.rpm"
LACT_F40="https://github.com/ilya-zlobintsev/LACT/releases/download/v0.6.0/lact-libadwaita-0.6.0-0.x86_64.fedora-40.rpm"
LACT_F41="https://github.com/ilya-zlobintsev/LACT/releases/download/v0.6.0/lact-libadwaita-0.6.0-0.x86_64.fedora-41.rpm"
# FIXME: if not GNOME, then headless : https://github.com/ilya-zlobintsev/LACT/releases/download/v0.5.5/lact-headless-0.5.5-0.x86_64.fedora-40.rpm
# https://github.com/ilya-zlobintsev/LACT/releases/download/v0.5.5/lact-headless-0.5.5-0.x86_64.fedora-39.rpm

# Color and Formatting Definitions
export RESET=$(tput sgr0)
export RED=$(tput setaf 1)
export GREEN=$(tput setaf 2)
export YELLOW=$(tput setaf 3)
export BLUE=$(tput setaf 4)
export PURPLE=$(tput setaf 5)

color_text() {
    local color_code=$1
    local text=$2
    echo "$(tput setaf $color_code)$text$(tput sgr0)"
}

check_network_connection() {
    if ! ping -c 1 fedoraproject.org &> /dev/null; then
        log_msg "No network connection. Please check your internet connection and try again."
        exit 1
    else
        log_msg "There is a working network connection."
    fi
}


#===================================================================================
# Log Setup and configuration
# Source : https://github.com/Gaming-Linux-FR/Architect/blob/main/src/cmd.sh
#===================================================================================

# Set default configuration
#use verbose=true as default as long as this script is not stabilised
VERBOSE=false
NO_GAMING_TOOLS=false
LOG_FILE="$(dirname "$(realpath "$0")")/logfile_Fedora_GLF_$(date "+%Y%m%d-%H%M%S").log"

function script_help() {
    echo "Fedora Linux setup for gaming and content creation"
    echo "More informations: https://codeberg.org/Gaming-Linux-FR/Fedora-GLF"
    echo
    echo "Syntax: $(basename "$0") [-h|--help|-v|--verbose|--no-gaming-tools]"
    echo "Options:"
    echo "-h, --help            Print this help."
    echo "-v, --verbose         Verbose mode."
    echo "--no-gaming-tools     Do not install those packages: goverlay, mangohud, vkBasalt, libcec, input-remapper, com.vysp3r.ProtonPlus (Proton Plus from flathub)"
}

function args() {
    options=$( getopt -o hv --long help,verbose,no-gaming-tools -- "$@" )
    if [ $? -ne 0 ]; then
        echo "Incorrect option provided. Exiting!"
        exit 1
    fi
    eval set -- "$options"
    while true; do
        case "$1" in
        -h | --help)
            script_help
            exit 0
            ;;
        -v | --verbose)
            VERBOSE=true
            ;;
        --no-gaming-tools)
            NO_GAMING_TOOLS=true
            ;;
        --)
            shift
            break
            ;;
        esac
        shift
    done
}

progress_dots() {
    local comment="$1"
    waiting_animation=( '[    ]' '[=   ]' '[==  ]' '[=== ]' '[ ===]' '[  ==]' '[   =]' '[    ]' '[   =]' '[  ==]'  '[ ===]' '[=== ]' '[==  ]' '[=   ]' )
    local i=0
    echo -n "${comment} "
    tput civis # Hide the terminal cursor
    while kill -0 $job_pid 2> /dev/null; do
    	if sudo -n true 2>/dev/null; then 
     		#echo "I got sudo"
      #else
        #echo "I don't have sudo"
      	echo -n "${GREEN}${waiting_animation[$i]}${RESET}"
      	tput cub 6 # move cursor 6 steps left
      	sleep 0.2
      	i=$((i+1))
      	if [[ ${i} == ${#waiting_animation[@]} ]]; then
	  			i=0
        fi
      fi
    done
    tput cnorm # Restore the terminal cursor
    echo "${GREEN}[====]${RESET}"
}

exit_status() {
    local exit_status=$?
    local -r comment="$1"
    
    echo "[INFO]: Exit status: ${exit_status}" >>"${LOG_FILE}"
		# Not all exit status -ne 0 are errors!
    #if [[ ${exit_status} -ne 0 ]]; then
    #    printf "%b\n" "\033[1A\033[2K${comment} ${RED}\u2718${RESET}"
    #    log_msg "$(eval_gettext "\${RED}Error: installation failed\${RESET}")"
    #else
    #    printf "%b\n" "\033[1A\033[2K${comment} ${GREEN}\u2714${RESET}"
    #fi
}

# Function to log messages
log() {
    local level=$1
    local message=$2
    echo "[$(date "+%Y-%m-%d %H:%M:%S")] $level: $message" >> "$LOG_FILE"
}

# Function to display and log messages
log_msg() {
    local message=$1
    echo "${GREEN}$message${RESET}"
    log INFO "$message"
}

# Function to execute and log commands
exec_command() {
    local command="$1"
    local log_command="Executing: $command"
    if [ "$VERBOSE" = true ]; then
    	log_command+=" (Verbose)"
    fi
    log INFO "$log_command"
    if [ "$VERBOSE" = true ]; then
    	eval "LC_ALL=C $command" 2>&1 | tee -a "$LOG_FILE" || { log ERROR "Failed command: $command"; return 1; }
    else
        eval "LC_ALL=C $command" >> "$LOG_FILE" 2>&1 &
        job_pid=$!
        progress_dots "${YELLOW}Executing:${RESET} ${command}"
        wait -n
        exit_status "${log_command}"
        #|| { log ERROR "Failed command: $command"; return 1; }
    fi
}

# Function to initialize log file
init_log() {
    touch "$LOG_FILE" || { log ERROR "Failed to create log file"; exit 1; }
    exec_command "git pull"
    local git_hash=$(git rev-parse HEAD 2>/dev/null || echo "Git not available")
    echo -e "Commit hash: $git_hash" >> "$LOG_FILE"
    echo -e "Log file: $LOG_FILE\n" >> "$LOG_FILE"
}

# Function to set up logging
log_setup() {
    init_log
}

#===================================================================================
# Check for system updates
# Source : https://docs.fedoraproject.org/en-US/fedora/latest/system-administrators-guide/package-management/DNF/#sec-Checking_For_and_Updating_Packages
#===================================================================================
# We need an up to date system !
updates_rpm() {
    log_msg "Checking for system updates:"
    if dnf check-update --refresh; then
        log_msg "System is up to date."
    else
        local errmsg=$(color_text 1 "[X] The script requires an updated system. Please update and reboot, then rerun the script.")
        log_msg "$errmsg"
        exit 1
    fi
}


#===================================================================================
# DNF configuration
# Source : https://linuxtricks.fr/wiki/fedora-script-post-installation
#===================================================================================
configure_dnf() {
    log_msg "Optimizing DNF:"
    # https://github.com/fedora-infra/mirrormanager2
    # It automatically selects the "best" mirror for a given user based on a set of fallback heuristics.
    # https://dnf5.readthedocs.io/en/latest/dnf5.conf.5.html
    # fastestmirror
    # If enabled, TCP socket latency is used to find the closest available mirror. A mirror is then selected at random with less than twice the lowest latency for load balancing purposes. This overrides the order provided by the mirrorlist/metalink file itself, and does not take into consideration mirrorlist parameters such as mirror bandwidth nor preferred mirrors for client IP addresses.
    # Thus removing this option!
    #grep -Fq "fastestmirror=" /etc/dnf/dnf.conf || exec_command "echo 'fastestmirror=true' | sudo tee -a /etc/dnf/dnf.conf"
    grep -Fq "max_parallel_downloads=" /etc/dnf/dnf.conf || exec_command "echo 'max_parallel_downloads=20' | sudo tee -a /etc/dnf/dnf.conf"
    grep -Fq "countme=" /etc/dnf/dnf.conf || exec_command "echo 'countme=true' | sudo tee -a /etc/dnf/dnf.conf"
}

#===================================================================================
# Check if Secure Boot is enabled
#===================================================================================
is_secure_boot_enabled() {
    mokutil --sb-state | grep -q "SecureBoot enabled"
    return $?
}

#===================================================================================
# Firmwares configuration
# Source : https://github.com/fwupd/fwupd#basic-usage-flow-command-line
#===================================================================================
update_firmwares() {
    log_msg "Firmwares update:"
    exec_command "sudo fwupdmgr get-devices"
    exec_command "sudo fwupdmgr refresh --force"
    #FIXME: we need to log those 2 command outputs. As of now this will break with set -e
    #RC=0
    exec_command "sudo fwupdmgr get-updates" #|| RC=$?
    exec_command "sudo fwupdmgr update" #|| RC=$?
#FIXME: the exit satus are wrong, from "man fwupdmgr":
#EXIT STATUS
#Commands that successfully execute will return “0”, with generic failure as “1”.
#There are also several other exit codes used: A return code of “2” is used for commands that have no actions but were successfully executed, and “3” is used when a resource was not found.
    #if [[ $RC -eq 0 ]]; then
    #    log_msg "Firmware updated successfully."
    #elif [[ $RC -eq 1 ]]; then
    #    log_msg "No firmware updates available."
    #else
    #    log_msg "Failed to update firmware."
    #fi
}

firmware_management() {
    log_msg "Install GNOME Firmware."
    exec_command "sudo dnf install -y gnome-firmware"
}

system_setup() {
updates_rpm
configure_dnf
# update_firmwares # Replaced with gnome-firmware
firmware_management
}

#===================================================================================
# RPM Fusion configuration
# Source : https://rpmfusion.org/Configuration
#===================================================================================
add_rpmfusion() {
    log_msg "Setting up RPM Fusion repositories:"
    exec_command "sudo dnf install -y https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm https://mirrors.rpmfusion.org/nonfree/fedora/rpmfusion-nonfree-release-$(rpm -E %fedora).noarch.rpm"
    exec_command "sudo dnf config-manager -y --enable fedora-cisco-openh264"
    exec_command "sudo dnf install -y rpmfusion-nonfree-release-tainted"
    exec_command "sudo dnf update -y @core"
    exec_command "sudo dnf install -y rpmfusion-free-appstream-data rpmfusion-nonfree-appstream-data"
}

#===================================================================================
# Flathub configuration
# Source : https://flatpak.org/setup/Fedora
#===================================================================================
add_third_party() {
# change the command to "sudo fedora-third-party enable"
# this will enable flathub and also some dnf repositories, namely: "copr for pycharm", "google-chrome", "RPM fusion NVIDIA driver" and "RPM Fusion Steam". The last 2 are unecessary if RPM fusion is fully enabled...
# Source: https://fedoraproject.org/wiki/Changes/Third_Party_Software_Mechanism
# /var/lib/fedora-third-party/state gives the current state for each third party
# We could enable custom repositories using /usr/lib/fedora-third-party/conf.d (with either dnf or flatpak)
    log_msg "Adding Flathub repository, copr for pycharm, google-chrome, RPM fusion NVIDIA driver and RPM Fusion Steam:"
    exec_command "sudo fedora-third-party enable"
}

add_repositories() {
add_rpmfusion
add_third_party
}

#===================================================================================
# LACT Overclocking tool for AMD & NVIDIA GPUs
# Source : https://github.com/ilya-zlobintsev/LACT
#===================================================================================

install_lact() {
        fedora_version=$(cat /etc/fedora-release)
        if [[ $fedora_version =~ "39" ]]; then
        	log_msg "Overclocking tool LACT for Fedora 39:"
        	exec_command "sudo rpm -i $LACT_F39"
        elif [[ $fedora_version =~ "40" ]]; then
        	log_msg "Overclocking tool LACT for Fedora 40:"
        	exec_command "sudo rpm -i $LACT_F40"
        elif [[ $fedora_version =~ "41" ]]; then
        	log_msg "Overclocking tool LACT for Fedora 41:"
        	exec_command "sudo rpm -i $LACT_F41"
        else
        	log_msg "Could not install overclocking tool LACT."
        fi
}

#===================================================================================
# NVIDIA GPU configuration
# Source : https://rpmfusion.org/Howto/NVIDIA
#===================================================================================
nvidia_detect() {
    GPU_TYPE=$(lspci | grep -E "VGA|3D|Display" | cut -d ":" -f3)
    # use the ${var,,} syntax to convert to lowercase
    if [[ ${GPU_TYPE,,} =~ "nvidia" ]]; then
        log_msg "NVIDIA GPU detected:"
        log_msg "$GPU_TYPE"
        log_msg "Configuring for NVIDIA GPUs (2014+):"
        exec_command "sudo dnf install -y akmod-nvidia xorg-x11-drv-nvidia-cuda"
        exec_command "sudo dnf install -y xorg-x11-drv-nvidia-cuda-libs nvidia-vaapi-driver libva-utils vdpauinfo"
        # https://rpmfusion.org/Howto/Multimedia#Hardware_Accelerated_Codec
        exec_command "sudo dnf install -y libva-nvidia-driver.{i686,x86_64}"
        if is_secure_boot_enabled; then
            configure_secure_boot
        else
            log_msg "Secure Boot is not enabled, skipping Secure Boot configuration."
        fi
        install_lact
    else
        log_msg "No NVIDIA GPU detected, skipping NVIDIA driver installation."
    fi
}

#===================================================================================
# Secure Boot configuration for NVIDIA
# Source : https://rpmfusion.org/Howto/Secure Boot
#===================================================================================
configure_secure_boot() {
    log_msg "Configuring Secure Boot for NVIDIA drivers..."

    # Install necessary packages
    exec_command "sudo dnf install -y kmodtool akmods mokutil openssl"

    # Generate a key with default values
    log_msg "Generating Secure Boot key..."
    sudo kmodgenca -a
    if [[ $? -ne 0 ]]; then
        log_msg "${RED}Error generating Secure Boot key.${RESET}"
        exit 1
    fi

    # Import the public key into MOK
    log_msg "Importing the public key into MOK..."
    log_msg "You will now be prompted to create a password for the MOK key enrollment. Please note this password to use it during the reboot."
    sudo mokutil --import /etc/pki/akmods/certs/public_key.der
    if [[ $? -ne 0 ]]; then
        log_msg "${RED}Error importing the public key into MOK.${RESET}"
        exit 1
    fi

    log_msg "On the next boot, MOK Management will be launched. Choose 'Enroll MOK', then 'Continue', confirm with 'Yes' and enter the password created earlier."
    log_msg "WARNING: The keyboard is mapped to QWERTY!"
}
#===================================================================================
# Hardware acceleration
# Sources : https://rpmfusion.org/Howto/Multimedia
# https://fedoraproject.org/wiki/SIGs/HC#Installation
#===================================================================================
hardware_acceleration() {
    log_msg "GPU hardware acceleration :"
    # use the ${var,,} syntax to convert to lowercase
    if [[ ${GPU_TYPE,,} =~ "amd" ]]; then
        log_msg "AMD GPU detected:"
        log_msg "$GPU_TYPE"
        log_msg "Codecs for Mesa3D :"
        exec_command "sudo dnf swap -y mesa-va-drivers mesa-va-drivers-freeworld"
        exec_command "sudo dnf swap -y mesa-vdpau-drivers mesa-vdpau-drivers-freeworld"
        # i686 compat for Steam
        exec_command "sudo dnf swap -y mesa-va-drivers.i686 mesa-va-drivers-freeworld.i686"
        exec_command "sudo dnf swap -y mesa-vdpau-drivers.i686 mesa-vdpau-drivers-freeworld.i686"
        # RocM
        log_msg "Install ROCm:"
        exec_command "sudo usermod -a -G render,video $LOGNAME"
        exec_command "sudo dnf -y install rocm-opencl rocminfo rocm-clinfo rocm-hip rocm-runtime rocm-smi rocm-hip-devel"
        install_lact
    else
    		log_msg "No AMD GPU detected."
    fi
    # use the ${var,,} syntax to convert to lowercase
    if [[ ${GPU_TYPE,,} =~ "intel" ]]; then
        log_msg "INTEL GPU detected :"
        log_msg "$GPU_TYPE"
        log_msg "Codecs for Mesa3D :"
        exec_command "sudo dnf swap -y mesa-va-drivers mesa-va-drivers-freeworld"
        exec_command "sudo dnf swap -y mesa-vdpau-drivers mesa-vdpau-drivers-freeworld"
        # i686 compat for Steam
        exec_command "sudo dnf swap -y mesa-va-drivers.i686 mesa-va-drivers-freeworld.i686"
        exec_command "sudo dnf swap -y mesa-vdpau-drivers.i686 mesa-vdpau-drivers-freeworld.i686"
        log_msg "Multimedia:"
        exec_command "sudo dnf install -y intel-media-driver intel-opencl"
    else
    		log_msg "No INTEL GPU detected."
    fi
}

gpu() {
nvidia_detect
hardware_acceleration
}

#===================================================================================
# Fonts Microsoft
# Source : https://www.linuxcapable.com/install-microsoft-fonts-on-fedora-linux/
#===================================================================================
microsoft_fonts() {
    log_msg "Install Microsoft fonts:"
    exec_command "sudo dnf install -y curl cabextract xorg-x11-font-utils fontconfig mkfontscale mkfontdir xset"
# "rpm" command exit code: "the exit code equals the number of failed packages, capped at 255"
    #RC=0
    exec_command "sudo rpm -i https://downloads.sourceforge.net/project/mscorefonts2/rpms/msttcore-fonts-installer-2.6-1.noarch.rpm" #|| RC=$?
    #if [[ $RC -eq 0 ]]; then
    #    log_msg "Microsoft fonts installed successfully."
    #else
    #    log_msg "Failed to install Microsoft fonts."
    #fi
}

# Install various fonts
various_fonts() {
    log_msg "Installing fonts (Google Roboto, Mozilla Fira, dejavu, liberation, Google Noto Emoji-sans-serif, Adobe Source, Awesome, Google Droid, Red Hat Display, Red Hat Text, Red Hat Mono, Overpass, Overpass Mono):"
    exec_command "sudo dnf install -y 'google-roboto*' 'mozilla-fira*' fira-code-fonts dejavu-fonts-all liberation-fonts google-noto-emoji-fonts google-noto-color-emoji-fonts google-noto-sans-fonts google-noto-serif-fonts 'adobe-source-code*' adobe-source-sans-pro-fonts adobe-source-serif-pro-fonts fontawesome-fonts-all google-droid-fonts-all redhat-display-fonts redhat-mono-fonts redhat-text-fonts overpass-fonts overpass-mono-fonts"
}

coding_fonts() {
		log_msg "Installing coding fonts (Microsoft Cascadia fonts, Adobe Source Pro, Intel One Mono):"
		exec_command "sudo dnf install -y cascadia-fonts-all adobe-source-code-pro-fonts adobe-source-sans-pro-fonts adobe-source-serif-pro-fonts intel-one-mono-fonts"
}

fonts_downloader() {
    log_msg "A tool to download fonts from the web FontDownloader:"
    exec_command "flatpak install -y flathub org.gustavoperedo.FontDownloader"
}

install_fonts() {
microsoft_fonts
various_fonts
coding_fonts
fonts_downloader
}

# Install compression tools
compression_tools() {
    log_msg "Installing compression tools (7zip, rar, ace, lha):"
    exec_command "sudo dnf install -y p7zip p7zip-plugins unrar unace lha"
}

#===================================================================================
# Desktop Tools
#===================================================================================
various_softwares() {
    log_msg "Installing OpenRGB, Fastfetch, flatseal and uBlock Origin for Firefox:"
    # gamemode is installed by default
    exec_command "sudo dnf install -y openrgb fastfetch mozilla-ublock-origin"
    log_msg "Tools to manage flatpaks (Flatseal, Warehouse):"
    exec_command "flatpak install -y flathub com.github.tchx84.Flatseal"  
    exec_command "flatpak install -y flathub io.github.flattool.Warehouse"
}

#===================================================================================
# Multimedia configuration
# Source : https://rpmfusion.org/Howto/Multimedia
#===================================================================================
setup_multimedia() {
    log_msg "Setting up multimedia support:"
    exec_command "sudo dnf swap -y ffmpeg-free ffmpeg --allowerasing"
    exec_command "sudo dnf groupupdate -y multimedia --setopt='install_weak_deps=False' --exclude=PackageKit-gstreamer-plugin"
    exec_command "sudo dnf groupupdate -y sound-and-video"
}


#===================================================================================
# Various firmware
#===================================================================================

# Tainted nonfree is dedicated to non-FLOSS packages without a clear redistribution status by the copyright holder. But is allowed as part of hardware inter-operability between operating systems in some countries :
nonfree_firmware() {
    log_msg "Installing various non-free firmware packages (b43, broadcom-bt, dvb, nouveau):"
    exec_command "sudo dnf --repo=rpmfusion-nonfree-tainted install -y '*-firmware'"
}

#===================================================================================
# Wayland utilities
#===================================================================================

wayland_utilities() {
    log_msg "Utility to allow streaming Wayland windows to X applications:"
    exec_command "sudo dnf install -y xwaylandvideobridge"
}
utilities() {
compression_tools
various_softwares
setup_multimedia
nonfree_firmware
wayland_utilities
}

#===================================================================================
# Content creation tools
#===================================================================================

content_creation() {
log_msg "Installing DaVinci Helper:"
exec_command "sudo dnf copr enable -y herzen/davinci-helper"
exec_command "sudo dnf install -y davinci-helper"
}

#===================================================================================
# Gaming tools
#===================================================================================
gaming_tools() {
    if [[ "$NO_GAMING_TOOLS" = false ]]; then
        log_msg "Installing gaming tools (goverlay, mangohud, vkBasalt, libcec, input-remapper, Proton Plus):"
        exec_command "sudo dnf install -y goverlay mangohud vkBasalt libcec input-remapper"
        #FIXME: setup QT theme to breeze by default (otherwise it kinda breaks Goverlay)
        exec_command "sudo systemctl enable --now input-remapper"
        exec_command "sudo dnf install -y plasma-breeze-qt6 qt6ct"
        # setup a file in /etc/profile.d/ for all users
		# setup the current user in ~/.bash_profile
# Set default QT theme to Breeze instead of fusion
# Otherwise it breaks some UI like Goverlay

#export QT_QPA_PLATFORM=wayland
#export QT_QPA_PLATFORMTHEME=qt6ct
#export QT_STYLE_OVERRIDE=breeze
        exec_command "flatpak install -y flathub com.vysp3r.ProtonPlus"
        #exec_command "flatpak install -y flathub io.github.trigg.discover_overlay"
    else
        log_msg "*Not* installing gaming tools as requested by user (goverlay, mangohud, vkBasalt, libcec, input-remapper, Proton Plus)."
    fi
}

#===================================================================================
# Configure GNOME desktop
#===================================================================================
gnome_setup() {
    if [[ $(pgrep -c gnome-shell) -gt 0 ]]; then
        log_msg "Installing GNOME Tweaks and essential GNOME Shell extensions:"
        exec_command "sudo dnf install -y gnome-tweaks gnome-extensions-app gnome-shell-extension-appindicator gnome-shell-extension-caffeine gnome-shell-extension-gamemode gnome-shell-extension-gsconnect nautilus-gsconnect webextension-gsconnect"
        # replace gnome-extensions-app? Does it update extensions as gnome-extensions-app does?
        exec_command "flatpak install -y flathub com.mattjakeman.ExtensionManager page.tesk.Refine"

        if [[ ! -f /etc/dconf/db/local.d/00-extensions ]]; then
            log_msg "Setting up system-wide GNOME extensions:"
            exec_command "sudo tee /etc/dconf/db/local.d/00-extensions > /dev/null <<EOF
[org/gnome/shell]
enabled-extensions=['gsconnect@andyholmes.github.io', 'appindicatorsupport@rgcjonas.gmail.com', 'gamemode@christian.kellner.me', 'caffeine@patapon.info']
EOF"
            exec_command "sudo dconf update"
        else
            log_msg "System-wide GNOME extensions configuration already exists."
        fi
        #FIXME: This is broken for some reason. Tested on F40, should test on F39 and search bugzilla, seems off per documentations...
        #log_msg "enable extensions for the current user"
	#sleep 10
	#exec_command "gnome-extensions enable gsconnect@andyholmes.github.io"
	#exec_command "gnome-extensions enable appindicatorsupport@rgcjonas.gmail.com"
	##FIXME: this will brake as this extension is broken. Need better error management: this should not stop the script, we should find a way to check if an extension is avalaible.
	##exec_command "gnome-extensions enable gamemode@christian.kellner.me"
	#exec_command "gnome-extensions enable caffeine@patapon.info"
    fi
}

desktop_environment() {
gnome_setup
}

#===================================================================================
# Btrfs management tools
#===================================================================================
btrfs_management() {
    if lsblk -f | grep -q 'btrfs'; then
        log_msg "${GREEN}Btrfs format detected.${RESET}"
        if ! command_exists btrfs-assistant; then
            log_msg "${GREEN}Installing btrfs-assistant...${RESET}"
            exec_command "sudo dnf install -y btrfs-assistant"
        else
            log_msg "${GREEN}btrfs-assistant is already installed.${RESET}"
        fi
    else
        log_msg "${YELLOW}No Btrfs format detected.${RESET}"
    fi
}

command_exists() {
    command -v "$1" &> /dev/null
}

# Ask questions to the user
ask_question() {
    read -rp "$1 (y/N) : " choice
    if [[ "${choice,,}" == "y" ]]; then
        return 0
    else
        return 1
    fi
}

upload_logfile() {
		if ask_question "Do you want to upload the log file to a pastebin?"; then
    	log_msg "Uploading log file to pastebin..."
    	local -r url="$(curl -s -F 'file=@'"${LOG_FILE}" https://0x0.st)"
    	log_msg "Log file uploaded to ${url}"
    fi
}

# Main function to run all tasks
main() {
    log_setup
    check_network_connection
    system_setup
    add_repositories
    gpu
    install_fonts
    utilities
    content_creation
    gaming_tools
    desktop_environment
    btrfs_management
    upload_logfile
    log_msg "$(color_text 2 "[X] Script completed. Please reboot.")"
}

# Run the script
# Deal with script options if any:
args $0 "$@"
main
