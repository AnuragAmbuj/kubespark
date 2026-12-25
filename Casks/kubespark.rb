cask "kubespark" do
  arch arm: "arm64", intel: "x86_64"

  version "0.1.3-alpha.1"
  sha256 arm:   "1ad569cbb6215d29ea9110779a9b63e2a9f03559817c33947094de4080cad6a9",
         intel: "fa0511aafbfbd7982db03ca2e971c85d3919217984a3bce49c2ec8b8342b7300"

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
