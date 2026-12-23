cask "kubespark" do
  arch arm: "arm64", intel: "x86_64"

  version "0.1.1-alpha.1"
  sha256 arm:   "4159a3c23cf036db0a24f530e8923548b93aa39bb789da404a3b8e6c70f708b1",
         intel: "5e4a3ce73dd04c5b4f421380502ed5d4d49dd84ed38743f62a3526de3f0cb6cb"

  url "https://github.com/AnuragAmbuj/kubespark/releases/download/v#{version}/KubeSpark-#{version}-macos-#{arch}.zip"
  name "KubeSpark"
  desc "Native Kubernetes desktop client with incident DVR and FinOps"
  homepage "https://anuragambuj.github.io/kubespark/"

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