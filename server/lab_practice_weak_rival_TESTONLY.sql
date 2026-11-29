-- TEST-ONLY. Not balance, not product, not a normal victory.
-- Purpose: let a browser cycle reach a controlled win with survivors, to check persistence and the next encounter.
-- Apply after lab_practice_fixture.sql on a disposable database. Weakens only practice_demo_bot units.
BEGIN;
UPDATE entities SET hp_gen=1 WHERE id IN (SELECT entity_id FROM lab_owned_units WHERE player_id='practice_demo_bot');
COMMIT;
