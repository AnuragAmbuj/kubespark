cask "kubespark" do
  arch arm: "arm64", intel: "x86_64"

  version "0.1.2-alpha.1"
  sha256 arm:   "5719bbb3a3138b1a6ad886809437fdbc2e8138c4e854867cc2d6e3c4189061e7",
         intel: "46c42887e1a88fad8504b758ad60a41eeca30b72e7ae6d1843b61081d447f41b"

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
