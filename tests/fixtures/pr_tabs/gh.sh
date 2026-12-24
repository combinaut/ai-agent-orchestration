#!/bin/sh
set -eu
printf '%s\n' "$@" >> "$PR_TABS_FIXTURE/gh.calls"
case "${GH_MODE-}" in
  states)
    printf '%s\n' '{"data":{"p0":{"pullRequest":{"state":"MERGED","closedAt":"2026-12-19T00:00:00Z","title":"Finish café","headRefName":"feature","headRepository":{"nameWithOwner":"Acme/WebApp"}}},"p1":null},"errors":[{"message":"Could not resolve to a Repository"}]}'
    exit 1
    ;;
  states_missing)
    printf '%s\n' '{"data":{"p0":null},"errors":[{"message":"Could not resolve to a Repository"}]}'; exit 1
    ;;
  search) printf '%s\n' '{"data":{"search":{"issueCount":7,"nodes":[null,{},{"url":"https://github.com/acme/webapp/pull/7","title":"Open","headRefName":"feature","headRepository":null}],"pageInfo":{"endCursor":"page2","hasNextPage":true}}}}' ;;
  search_empty) printf '%s\n' '{"data":{"search":{"issueCount":0,"nodes":[]}}}' ;;
  search_error)
    printf '%s\n' '{"errors":[{"message":"bad search"},{"message":"bad cursor"}]}'; exit 1
    ;;
  repos) printf '%s\n' '{"data":{"r0":{"pullRequests":{"nodes":[{"number":10}]},"issues":{"nodes":[{"number":8}]}},"r1":{"issues":{"nodes":[{"number":20}]}},"r2":null}}' ;;
  repos_empty) printf '%s\n' '{"data":{"r0":{"pullRequests":{"nodes":[]},"issues":{"nodes":[]}}}}' ;;
  exit) exit 42 ;;
  stderr)
    printf ' authentication required \n' >&2; exit 1
    ;;
  large)
    printf '{"data":{"search":{"nodes":[{"url":"https://github.com/acme/webapp/pull/7","title":"'
    /usr/bin/head -c 1048576 /dev/zero | /usr/bin/tr '\000' x
    printf '"}]}}}\n'
    ;;
  *) exit 2 ;;
esac
