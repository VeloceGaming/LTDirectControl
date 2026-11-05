// Where the asset and review scripts find their Node packages (sharp,
// playwright): the folder in LT_NODE_MODULES when set, else the Node runtime
// the Codex app bundles under the user's home folder. No user folder is
// written into the scripts themselves.
const os = require('os'), path = require('path');
const dir = process.env.LT_NODE_MODULES ||
  path.join(os.homedir(), '.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules');
const load = name => require(path.join(dir, name));
load.dir = dir;
load.path = name => path.join(dir, name);
module.exports = load;
