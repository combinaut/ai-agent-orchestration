pub(super) const CURL: &str = r#"
for url; do
  if [ "$previous" = -o ]; then output=$url; fi
  previous=$url
done
echo "$*" >> "$HOME/calls"
case "$url" in
  */releases/latest) printf '%s' '{"tag_name":"v99.0.0","body":"* change one\n- change two"}';;
  *.sha256) /usr/bin/shasum -a 256 "$HOME/download" || /usr/bin/sha256sum "$HOME/download";;
  */orch-*) /bin/cat "$HOME/download" > "$output";;
  *) exit 1;;
esac"#;
pub(super) const NEW: &str = r#"
case "$1" in
 --version) echo "orch 99.0.0";;
 setup) echo refreshed >> "$HOME/calls";;
 *) exit 1;;
esac"#;
