#!/usr/bin/env bash
# Builds the iOS store edition, uploads it to TestFlight, and distributes to both 内部测试 and 公开测试.
#   scripts/testflight.sh <build-number> [whats-new-zh] [whats-new-en]
# Set SKIP_EXTERNAL=1 to skip submitting to the external 公开测试 group.
# Needs ~/.appstoreconnect/subcast.env (ASC_KEY_ID, ASC_ISSUER_ID, ASC_PROFILE_UUID), the key at
# ~/.appstoreconnect/private_keys/AuthKey_<ASC_KEY_ID>.p8, and an Apple Distribution certificate in the keychain.
# Nothing secret lives in the repo.
set -euo pipefail
BUILD="${1:?usage: scripts/testflight.sh <build-number> [whats-new-zh] [whats-new-en]}"
WHATS_NEW_ZH="${2:-}"
WHATS_NEW_EN="${3:-}"
source "$HOME/.appstoreconnect/subcast.env"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ARCHIVE="$ROOT/src-tauri/gen/apple/build/subcast-mobile_iOS.xcarchive"
OPTS="$(mktemp -t subcast-export).plist"
trap 'rm -f "$OPTS"' EXIT

cd "$ROOT"
node -e "const f='src-tauri/tauri.conf.json',c=require('./'+f);c.bundle.iOS.bundleVersion='$BUILD';require('fs').writeFileSync(f,JSON.stringify(c,null,2)+'\n')"
# The store edition: YouTube only through YouTube's own player, never downloaded (see src/lib/edition.ts).
VITE_STORE=1 npx tauri ios build --archive-only --export-method app-store-connect --features store

cat > "$OPTS" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>method</key><string>app-store-connect</string>
  <key>destination</key><string>upload</string>
  <key>teamID</key><string>BRCU3DPFH4</string>
  <key>signingStyle</key><string>manual</string>
  <key>signingCertificate</key><string>Apple Distribution</string>
  <key>provisioningProfiles</key><dict><key>ai.qiaomu.subcast.mobile</key><string>$ASC_PROFILE_UUID</string></dict>
  <key>uploadSymbols</key><true/>
  <key>manageAppVersionAndBuildNumber</key><false/>
</dict></plist>
PLIST

xcodebuild -exportArchive -archivePath "$ARCHIVE" -exportOptionsPlist "$OPTS" -exportPath "$(mktemp -d)" \
  -authenticationKeyPath "$HOME/.appstoreconnect/private_keys/AuthKey_$ASC_KEY_ID.p8" \
  -authenticationKeyID "$ASC_KEY_ID" -authenticationKeyIssuerID "$ASC_ISSUER_ID"
echo "Uploaded build $BUILD. It reaches 内部测试 automatically once Apple finishes processing."
if [[ "${SKIP_EXTERNAL:-0}" != "1" ]]; then
  echo "Waiting for build $BUILD processing and submitting to external TestFlight (公开测试)..."
  node "$ROOT/scripts/testflight-external.mjs" "$BUILD" "$WHATS_NEW_ZH" "$WHATS_NEW_EN"
fi
