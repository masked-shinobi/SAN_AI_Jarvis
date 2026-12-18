CREATE TABLE IF NOT EXISTS skill_policy (
  action TEXT NOT NULL,
  version INTEGER NOT NULL CHECK(version >= 1),
  enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),
  PRIMARY KEY(action,version)
);
INSERT OR IGNORE INTO skill_policy(action,version,enabled) VALUES
 ('draft',1,1),('mark_read',1,1),('mark_unread',1,1),('star',1,1),('unstar',1,1),
 ('append',1,1),('todo',1,1),('rename',1,1);
