import{describe,it,expect}from'vitest';import{reconcileOrder,shiftIndividual}from'../preparation';
describe('individual trial order',()=>{
 it('keeps explicit order while appending newly selected IDs in roster order',()=>{expect(reconcileOrder(['b','a'],['a','b','c'],['a','b','c'])).toEqual(['b','a','c'])});
 it('removes deselected or duplicate IDs without moving surviving individuals',()=>{expect(reconcileOrder(['c','b','b','gone'],['a','b','c'],['a','b','c'])).toEqual(['c','b','a'])});
 it('moves an individual without moving its equipment binding',()=>{const gear={a:'area',b:'push'};const next=shiftIndividual(['a','b'],'b',-1);expect(next).toEqual(['b','a']);expect(gear[next[0] as keyof typeof gear]).toBe('push')});
 it('keeps bounds and unknown IDs unchanged',()=>{expect(shiftIndividual(['a','b'],'a',-1)).toEqual(['a','b']);expect(shiftIndividual(['a'],'unknown',1)).toEqual(['a'])});
});

import{readTrialChoices}from'../preparation';
it('restores only valid trial choices, never arbitrary or incompatible equipment',()=>{expect(readTrialChoices('["FiloTorbellino","PlacaPulso","OrbeTeleport"]')).toEqual(['FiloTorbellino','PlacaPulso','OrbeTeleport']);for(const s of[null,'bad','{}','["Unknown","PlacaPulso","OrbeTeleport"]','["FiloEstocada"]'])expect(readTrialChoices(s)).toEqual(['FiloEstocada','PlacaFortaleza','OrbeSingularidad'])});

import{readTrialOrder}from'../preparation';
it('restores a complete permutation only, without reassigning equipment',()=>{expect(readTrialOrder('[2,0,1]')).toEqual([2,0,1]);for(const value of[null,'bad','[0,0,1]','[0,1,3]','[0,1]','["0",1,2]'])expect(readTrialOrder(value)).toEqual([0,1,2]);});

it('restores repeated shapes with distinct skills on stable trial individuals',()=>{expect(readTrialChoices('["OrbeTeleport","OrbeSingularidad","FiloEstocada"]')).toEqual(['OrbeTeleport','OrbeSingularidad','FiloEstocada'])});

import{readSavedPreparation}from'../preparation';
it('restores saved selection in explicit ID order, never by shape or array slot',()=>{const roster=[{id:7,shape:'triangle',life:'alive'},{id:42,shape:'triangle',life:'alive'}];const raw='[{"individual_id":"42","ability":"FiloTorbellino"},{"individual_id":"7","ability":"FiloEstocada"}]';expect(readSavedPreparation(raw,roster)).toEqual([{individual_id:'42',ability:'FiloTorbellino'},{individual_id:'7',ability:'FiloEstocada'}]);expect(readSavedPreparation(raw,roster.reverse())[0].individual_id).toBe('42')});
it('discards unavailable, foreign, duplicate and incompatible remembered choices',()=>{const roster=[{id:7,shape:'triangle',life:'dead'},{id:42,shape:'triangle',life:'alive'},{id:43,shape:'square',life:'alive',locked:true}];const raw=JSON.stringify([{individual_id:'7',ability:'FiloEstocada'},{individual_id:'42',ability:'FiloTorbellino'},{individual_id:'43',ability:'PlacaPulso'}]);expect(readSavedPreparation(raw,roster)).toEqual([{individual_id:'42',ability:'FiloTorbellino'}]);expect(readSavedPreparation('[{"individual_id":"42","ability":"OrbeTeleport"}]',roster)).toEqual([]);expect(readSavedPreparation('[{"individual_id":"999","ability":"FiloEstocada"}]',roster)).toEqual([]);expect(readSavedPreparation('bad',roster)).toEqual([]);expect(readSavedPreparation(JSON.stringify(Array(4).fill({individual_id:'42',ability:'FiloTorbellino'})),roster)).toEqual([])});

import{deploymentSlots}from'../preparation';
it('formation is identity based independently of activation order',()=>{expect(deploymentSlots([1,2,3],['3','1','2'])).toEqual([2,0,1]);expect(deploymentSlots([1,2,3],['3','1'])).toEqual([2,0]);expect(deploymentSlots([1,2,3],['4','3','1'])).toEqual([1,2,0]);expect(deploymentSlots([],['3','1'])).toEqual([0,1]);});
