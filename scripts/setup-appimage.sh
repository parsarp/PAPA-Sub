#!/bin/sh
set -eu
sudo apt-get update
fuse=libfuse2
if apt-cache show libfuse2t64 >/dev/null 2>&1; then fuse=libfuse2t64; fi
sudo apt-get install -y ffmpeg xdg-utils "$fuse"
