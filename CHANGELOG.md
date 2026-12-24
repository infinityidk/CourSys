# Changelog

## [2.1.0](https://github.com/infinityidk/CourSys/compare/v2.0.0...v2.1.0) (2026-12-24)


### Features

* connect Codex to CourSys through a local MCP server ([6802500](https://github.com/infinityidk/CourSys/commit/6802500ce9e65b067db583690726e123d54c5543))


### Bug Fixes

* avoid unnecessary horizontal scrolling in the course catalog ([5452034](https://github.com/infinityidk/CourSys/commit/5452034582872a728faced3b4b62760e61aed6f4))
* retry transient TIS heartbeat failures before warning users ([4ffc345](https://github.com/infinityidk/CourSys/commit/4ffc345f26a096b4beb46e536b547ad9da6555b9))


### Dependencies

* bump zip from 4.6.1 to 9.0.5 ([641db91](https://github.com/infinityidk/CourSys/commit/641db9158711fee91dc26017ffd249200e2a3625))

## [2.0.0](https://github.com/infinityidk/CourSys/compare/v1.2.1...v2.0.0) (2026-12-20)


### ⚠ BREAKING CHANGES

* Only version 2 planner files can be imported. Desktop releases now ship as standalone executables without a data directory.

### Features

* accept structurally valid semesters ([173df4d](https://github.com/infinityidk/CourSys/commit/173df4dfdfa231a26e7b81eae56e2044f12945a5))
* unify course selection and timetable planning ([ae10754](https://github.com/infinityidk/CourSys/commit/ae107544c2d57aa007edc809642a248a66f2f5a8))


### Bug Fixes

* accept any valid catalog semester ([df64a41](https://github.com/infinityidk/CourSys/commit/df64a41d4bc69081f13f8e199424185ec81d1d15))
* align catalog with planner and TIS identity ([771e351](https://github.com/infinityidk/CourSys/commit/771e351da2068f255101bc76c73eac824035b346))
* carry semester through enrollment mutations ([a1e2b5f](https://github.com/infinityidk/CourSys/commit/a1e2b5fd1baef9b4304fc02daf020efbb307213f))
* centralize authenticated frontend state ([3029ecd](https://github.com/infinityidk/CourSys/commit/3029ecdc5aa5ebdedd9da067037a8428f271f58e))
* harden TIS data handling ([8439222](https://github.com/infinityidk/CourSys/commit/843922272d299e5f400677493c43c3aff47791fc))
* preserve planner search correctness ([85e8374](https://github.com/infinityidk/CourSys/commit/85e83741c575ca63dd44b20ae98eedd0c20a3fea))
* refresh dependencies by resource identity ([dc5bdb7](https://github.com/infinityidk/CourSys/commit/dc5bdb724232516383e83aef38a1ccd0f344031a))
* secure local session boundaries ([faa1dfe](https://github.com/infinityidk/CourSys/commit/faa1dfef71c10ec99d4c1fcc53cd7bf3b16a9586))
* verify origin on enrollment mutations ([04d0ea4](https://github.com/infinityidk/CourSys/commit/04d0ea4895e88f627ccaabd256b6373db710a848))


### Dependencies

* **backend:** update dependencies ([bf7dd78](https://github.com/infinityidk/CourSys/commit/bf7dd7815a7f30af0c06ac1495ebd6d88b9bb80d))
* **frontend:** update dependencies ([e5f5d70](https://github.com/infinityidk/CourSys/commit/e5f5d7000e0961033359a3a08d1c75e66da528e8))
* update wayland XML parser ([3641151](https://github.com/infinityidk/CourSys/commit/3641151ff1f1781ddf00bd65b929c7fef732f758))

## [1.2.1](https://github.com/infinityidk/CourSys/compare/v1.2.0...v1.2.1) (2026-06-27)


### Bug Fixes

* syllabus for past semesters ([984dc44](https://github.com/infinityidk/CourSys/commit/984dc447b4295ba16b6c5ea93b40f63393627f16))
* update search placeholder ([abd6a2a](https://github.com/infinityidk/CourSys/commit/abd6a2abe1ebfa5f1f7ca4d5b440d08f63c9f94b))

## [1.2.0](https://github.com/infinityidk/CourSys/compare/v1.1.1...v1.2.0) (2026-06-27)


### Features

* add GPA and ranking summary ([35e6321](https://github.com/infinityidk/CourSys/commit/35e63218c8b62b36cea020b5f4419ef13eb6b486))
* implement update checker ([9f308ec](https://github.com/infinityidk/CourSys/commit/9f308ec367b7839bbbb384bff3fcb18f3abde923))


### Bug Fixes

* hide console window on Windows release builds ([7d8df07](https://github.com/infinityidk/CourSys/commit/7d8df0752cf08ab3c80b3fda81bdd1fea1b37dd8))

## [1.1.1](https://github.com/infinityidk/CourSys/compare/v1.1.0...v1.1.1) (2026-06-26)


### Bug Fixes

* export planner and schedule via native dialogs ([3f96dfd](https://github.com/infinityidk/CourSys/commit/3f96dfdf31c7f05af0b3bb6f5d386b322f0d0b98))
* redirect blank targets to browser ([69ba6d1](https://github.com/infinityidk/CourSys/commit/69ba6d12f4e744a91821eb26e99d957b6401c9e5))
* sync semester ([b65f225](https://github.com/infinityidk/CourSys/commit/b65f225310f184ec5f06d3092f26d00cd43ae641))

## [1.1.0](https://github.com/infinityidk/CourSys/compare/v1.0.0...v1.1.0) (2026-06-25)


### Features

* implement native webview ([a54ad04](https://github.com/infinityidk/CourSys/commit/a54ad0420e4707c08cc58912d03621acad9baf32))

## 1.0.0 (2026-06-24)


### Features

* initial release ([add7884](https://github.com/infinityidk/CourSys/commit/add7884ece82affcf337c593fc08f0f5930ab2d2))
