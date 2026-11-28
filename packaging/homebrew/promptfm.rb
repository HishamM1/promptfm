class Promptfm < Formula
  desc "Local coding soundtrack companion powered by your existing agent"
  homepage "https://promptfm.hishammedhat.com"
  version "0.1.1"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/HishamM1/promptfm/releases/download/v0.1.1/promptfm-aarch64-apple-darwin-v0.1.1.tar.gz"
      sha256 "18ff9f744e29f0c66c35d1f1d04599f669edd1f3ee78a809b6be2494265f7464"
    end
    on_intel do
      url "https://github.com/HishamM1/promptfm/releases/download/v0.1.1/promptfm-x86_64-apple-darwin-v0.1.1.tar.gz"
      sha256 "ebcfdf4b05d4c2bde81dd79680028cf6e14b276ff424bde08c22923c3072ecf8"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/HishamM1/promptfm/releases/download/v0.1.1/promptfm-aarch64-unknown-linux-gnu-v0.1.1.tar.gz"
      sha256 "f37d70898a445c950d3c3e92e2f7dfadc71feca113631547adc4d418597b394a"
    end
    on_intel do
      url "https://github.com/HishamM1/promptfm/releases/download/v0.1.1/promptfm-x86_64-unknown-linux-gnu-v0.1.1.tar.gz"
      sha256 "b6a1b8c1ec410348419c57bd70dc73af4b9d4fb4e48c0d5c4d644eb6bc031bd9"
    end
  end

  def install
    bin.install "promptfm"
  end

  test do
    assert_equal "promptfm #{version}", shell_output("#{bin}/promptfm --version").strip
  end
end
