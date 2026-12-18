#!/bin/sh
# Set or roll back the official ID-token userinfo assertion without changing
# any other app field. Run as monopoly on bmdev. Never print the PAT.
set -eu
BASE=/home/monopoly/bm-production
STATE=${1:-true}
case "$STATE" in true|false) ;; *) echo 'usage: set-oidc-userinfo-assertion.sh true|false' >&2; exit 2;; esac
PROJECT=$(python3 -c 'import json;print(json.load(open("'$BASE'/project-response.json"))["id"])')
APP=$(python3 -c 'import json;print(json.load(open("'$BASE'/app-response.json"))["appId"])')
BODY=$(mktemp);trap 'rm -f "$BODY"' EXIT
python3 - "$STATE" "$BODY" <<'PY'
import json,sys
p='/home/monopoly/bm-production/oidc-app-single-display-name.json'
d=json.load(open(p));d['idTokenUserinfoAssertion']=sys.argv[1]=='true'
json.dump(d,open(sys.argv[2],'w'))
PY
curl -fsS -X PUT -H 'Host: bmauth.piggy.link' -H "Authorization: Bearer $(cat "$BASE/secrets/admin.pat")" -H 'Content-Type: application/json' --data-binary "@$BODY" "http://127.0.0.1:8080/management/v1/projects/$PROJECT/apps/$APP/oidc_config"
