#!/bin/sh
set -eu

mkdir "$1"
cp site/CNAME "$1/"
cp site/install-pre.sh "$1/install-pre"
