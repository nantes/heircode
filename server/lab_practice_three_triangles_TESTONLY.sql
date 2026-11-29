-- TEST-ONLY. Makes practice_demo_a three triangles (same genes) for a 3-of-a-kind vs mixed web cycle. Not balance.
BEGIN;
UPDATE entities SET shape_type='triangle' WHERE id IN (SELECT entity_id FROM lab_owned_units WHERE player_id='practice_demo_a');
UPDATE lab_class_chips SET class='triangle' WHERE player_id='practice_demo_a';
UPDATE lab_chip_assignments SET ability='FiloEstocada' WHERE chip_id LIKE 'practice_demo_a_chip_%';
COMMIT;
