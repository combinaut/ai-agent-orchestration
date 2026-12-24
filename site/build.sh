#!/bin/sh
set -eu

mkdir "$1"
cp site/CNAME site/index.html "$1/"
cp get.sh "$1/install"
