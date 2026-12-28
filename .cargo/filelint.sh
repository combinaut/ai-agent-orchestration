#!/bin/sh

if ! find src tests -type f -name '*.rs' -exec sh -c '
  status=0
  for file do
    lines=$(wc -l < "$file") || exit 1
    lines=$(( $lines + 0 ))
    if [ "$lines" -gt 200 ]; then
      printf "%s has %s lines (limit: 200).\n" "$file" "$lines" >&2
      status=1
    fi
  done
  exit "$status"
' sh {} +; then
  printf '%s\n' 'Split long files by concern into modules named after what they hold.' >&2
  exit 1
fi
