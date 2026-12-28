class Quickoffice < Formula
  desc "Pure-Rust, zero-Office/LibreOffice AI Word, Excel, PowerPoint & PDF engine (MCP + CLI + JS-VM)"
  homepage "https://github.com/quickagent-lab/quickoffice"
  license "Apache-2.0"
  head "https://github.com/quickagent-lab/quickoffice.git", branch: "main"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args(path: "crates/quickoffice")
  end

  test do
    assert_match "quickoffice", shell_output("#{bin}/quickoffice --version")
  end
end
