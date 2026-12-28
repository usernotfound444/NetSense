import { describe, it, expect } from 'vitest';
import {percentile,formatRate,volume,validRange,formatVolume,filterEvents} from './metrics';
describe('metrics',()=>{it('handles missing samples',()=>{expect(percentile([],0.95)).toBeNull();expect(formatRate(null)).toBe('—')});it('uses nearest rank',()=>{expect(percentile([4,1,3,2],0.95)).toBe(4);expect(percentile([4,1,3,2],0.5)).toBe(2)});it('labels decimal volumes',()=>expect(volume(1000000)).toBe('1.00 MB'))});
describe('workspace state helpers',()=>{
  it('rejects invalid and excessive ranges',()=>{
    expect(validRange(NaN,10)).toBe(false);expect(validRange(10,10)).toBe(false);
    expect(validRange(0,366*86400000)).toBe(false);expect(validRange(0,86400000)).toBe(true);
  });
  it('formats large volumes and filters events',()=>{
    expect(formatVolume(2e9)).toBe('2.00 GB');
    expect(filterEvents([[1,'Gateway changed'],[2,'Call marked']],' CALL ')).toEqual([[2,'Call marked']]);
  });
});
