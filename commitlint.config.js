// Conventional Commits, as checked by the Commit lint workflow:
//   <type>(<optional scope>): <subject>
// e.g. "feat: add private mode", "fix(flatpak): allow bus names".
module.exports = {
  extends: ['@commitlint/config-conventional'],
};
