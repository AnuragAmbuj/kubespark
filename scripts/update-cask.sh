#!/usr/bin/env bash
set -euo pipefail

# Generate Casks/kubespark.rb from built macOS release zips in dist/releases/.
#
# Usage:
#   ./scripts/update-cask.sh [version]

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION="${1:-${KUBESPARK_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)}}"
ARM_ZIP="dist/releases/KubeSpark-${VERSION}-macos-arm64.zip"
INTEL_ZIP="dist/releases/KubeSpark-${VERSION}-macos-x86_64.zip"

for f in "$ARM_ZIP" "$INTEL_ZIP"; do
  if [[ ! -f "$f" ]]; then
    echo "Missing release archive: $f" >&2
    exit 1
  fi
done

REPO_URL="$(git remote get-url origin | sed -e 's/\.git$//' -e 's|^git@github.com:|https://github.com/|')"
HOMEPAGE="https://anuragambuj.github.io/kubespark/"
ARM_SHA="$(shasum -a 256 "$ARM_ZIP" | awk '{print $1}')"
INTEL_SHA="$(shasum -a 256 "$INTEL_ZIP" | awk '{print $1}')"

mkdir -p Casks
cat > Casks/kubespark.rb <<EOF
cask "kubespark" do
  arch arm: "arm64", intel: "x86_64"

  version "${VERSION}"
  sha256 arm:   "${ARM_SHA}",
         intel: "${INTEL_SHA}"

  url "${REPO_URL}/releases/download/v#{version}/KubeSpark-#{version}-macos-#{arch}.zip"
  name "KubeSpark"
  desc "Native Kubernetes desktop client with incident DVR and FinOps"
  homepage "${HOMEPAGE}"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on macos: ">= :big_sur"

  app "KubeSpark.app"

  caveats <<~EOS
    KubeSpark is ad-hoc signed and not notarized by Apple.
    On first launch, approve it in System Settings -> Privacy & Security -> Open Anyway,
    or clear the quarantine flag:
      xattr -dr com.apple.quarantine /Applications/KubeSpark.app
  EOS

  zap trash: [
    "~/Library/Application Support/kubespark",
    "~/Library/Caches/com.kubespark.KubeSpark",
    "~/Library/Preferences/com.kubespark.KubeSpark.plist",
  ]
end
EOF

echo "Updated Casks/kubespark.rb for v${VERSION}"
echo "  arm64:  ${ARM_SHA}"
echo "  x86_64: ${INTEL_SHA}"