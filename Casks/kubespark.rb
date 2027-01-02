cask "kubespark" do
  arch arm: "arm64", intel: "x86_64"

  version "0.2.0-alpha.1"
  sha256 arm:   "feeda33834a22739a240950764b401bc9bf47ed0f0c5bc8731dee8fc8b3db682",
         intel: "3f34ced207c8ff39336e3feebbe6536961f73440f3a4312b586e9c5dc5d3a25b"

  url "https://github.com/AnuragAmbuj/kubespark/releases/download/v#{version}/KubeSpark-#{version}-macos-#{arch}.zip"
  name "KubeSpark"
  desc "Native Kubernetes desktop client with incident DVR and FinOps"
  homepage "https://anuragambuj.github.io/kubespark/"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on macos: :big_sur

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
