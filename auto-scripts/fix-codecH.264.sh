#!/usr/bin/env bash
#
# Name: install_codecs.sh
# Version: 1.0.0
# Author: shirushimori
# Sudo: true
# Tags: codec, multimedia, ffmpeg, distro
# Description: Install common multimedia codecs and FFmpeg support for:
#   - Ubuntu / Debian / Linux Mint
#   - Fedora / RHEL
#   - Arch Linux / Manjaro
#
# Usage:
#   sudo ./install_codecs.sh
#

set -e

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

info() {
    echo "[INFO] $*"
}

warn() {
    echo "[WARN] $*" >&2
}

error() {
    echo "[ERROR] $*" >&2
}

# This script must be run as root so package-manager and repository changes
# can be performed reliably.
if [[ "${EUID}" -ne 0 ]]; then
    error "Please run this script with sudo."
    exit 1
fi

# /etc/os-release is the standard source for Linux distribution metadata.
if [[ ! -r /etc/os-release ]]; then
    error "Cannot detect the Linux distribution: /etc/os-release is missing."
    exit 1
fi

# shellcheck disable=SC1091
source /etc/os-release

OS_ID="${ID,,}"
OS_ID_LIKE="${ID_LIKE,,}"

info "Detected operating system: ${PRETTY_NAME:-$OS_ID}"

# ---------------------------------------------------------------------------
# Ubuntu / Debian / Mint
# ---------------------------------------------------------------------------

install_debian_family() {
    info "Updating APT package information..."
    apt-get update

    info "Installing multimedia codecs and FFmpeg..."

    # ubuntu-restricted-extras contains commonly needed proprietary/non-free
    # multimedia components on Ubuntu. It may present Microsoft's TrueType
    # font EULA. DEBIAN_FRONTEND=noninteractive prevents an interactive
    # debconf prompt where the package supports it.
    #
    # If the EULA cannot be accepted automatically by the installed package
    # version, apt may still require user intervention.
    if [[ "$OS_ID" == "ubuntu" || "$OS_ID" == "linuxmint" ]]; then
        info "Installing ubuntu-restricted-extras (the Microsoft EULA may be shown)..."

        if ! DEBIAN_FRONTEND=noninteractive \
            apt-get install -y ubuntu-restricted-extras ffmpeg; then
            warn "Automatic installation of ubuntu-restricted-extras failed."
            warn "The Microsoft EULA may require manual confirmation."
            warn "Re-run the script interactively if necessary."
            exit 1
        fi
    else
        # Debian does not normally provide Ubuntu's ubuntu-restricted-extras
        # package. Enable the multimedia packages available through Debian.
        info "Debian detected; installing the available FFmpeg codec stack..."
        apt-get install -y ffmpeg
    fi
}

# ---------------------------------------------------------------------------
# Fedora / RHEL
# ---------------------------------------------------------------------------

install_fedora_family() {
    # RHEL-compatible systems may not ship the same repository-management
    # setup as Fedora. dnf's config-manager is supplied by dnf-plugins-core.
    info "Installing repository-management prerequisites..."
    dnf install -y dnf-plugins-core

    info "Enabling RPM Fusion repositories..."

    # RPM Fusion provides codec packages that Fedora does not ship in its
    # default repositories.
    dnf install -y \
        "https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm" \
        "https://mirrors.rpmfusion.org/nonfree/fedora/rpmfusion-nonfree-release-$(rpm -E %fedora).noarch.rpm"

    info "Updating package metadata..."
    dnf makecache

    info "Replacing ffmpeg-free with the full FFmpeg package..."

    # --allowerasing permits dnf to remove Fedora's ffmpeg-free package when
    # necessary so the complete FFmpeg package can be installed.
    dnf install -y --allowerasing ffmpeg

    info "Installing additional multimedia codec plugins..."
    dnf install -y \
        gstreamer1-plugins-bad-freeworld \
        gstreamer1-plugins-ugly \
        openh264
}

# ---------------------------------------------------------------------------
# Arch Linux / Manjaro
# ---------------------------------------------------------------------------

install_arch_family() {
    info "Updating the system and synchronizing package databases..."
    pacman -Syu --noconfirm

    info "Installing FFmpeg and multimedia codec plugins..."
    pacman -S --noconfirm \
        ffmpeg \
        gst-plugins-ugly \
        gst-plugins-bad \
        openh264
}

# ---------------------------------------------------------------------------
# Distribution dispatch
# ---------------------------------------------------------------------------

case "$OS_ID" in
    ubuntu|debian|linuxmint)
        install_debian_family
        ;;

    fedora|rhel)
        install_fedora_family
        ;;

    arch|manjaro)
        install_arch_family
        ;;

    *)
        # Some derivatives identify themselves through ID_LIKE. Only use
        # family detection for explicitly recognized families; otherwise
        # fail rather than making potentially unsafe package assumptions.
        if [[ "$OS_ID_LIKE" == *debian* ]] && \
           [[ "$OS_ID" == "pop" || "$OS_ID" == "elementary" ]]; then
            warn "Detected a Debian-derived distribution: $OS_ID"
            warn "This distribution is not explicitly supported by this script."
        elif [[ "$OS_ID_LIKE" == *fedora* ]]; then
            warn "Detected a Fedora-derived distribution: $OS_ID"
            warn "This distribution is not explicitly supported by this script."
        elif [[ "$OS_ID_LIKE" == *arch* ]]; then
            warn "Detected an Arch-derived distribution: $OS_ID"
            warn "This distribution is not explicitly supported by this script."
        fi

        error "Unsupported Linux distribution: ${PRETTY_NAME:-$OS_ID}"
        exit 1
        ;;
esac

# ---------------------------------------------------------------------------
# Completion
# ---------------------------------------------------------------------------

echo
info "Multimedia codec installation completed successfully."
info "Please restart your open media applications so they detect the new codecs."
info "If playback problems persist, reboot the system and try again."
