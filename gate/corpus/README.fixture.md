# nixdemo

nixdemo keeps a small machine's journal bounded and cleans old generations every week.
The modules are independent. Import `nixdemo.nixosModules.small` and set `nixdemo.small.enable = true;`.
It does not deliver updates; that is left to another project.
It writes a short report after every cleanup run.
