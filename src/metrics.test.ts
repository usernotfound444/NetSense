import { describe, it, expect } from 'vitest';
import {percentile,formatRate,volume} from './metrics';
describe('metrics',()=>{it('handles missing samples',()=>{expect(percentile([],0.95)).toBeNull();expect(formatRate(null)).toBe('—')});it('uses nearest rank',()=>{expect(percentile([4,1,3,2],0.95)).toBe(4);expect(percentile([4,1,3,2],0.5)).toBe(2)});it('labels decimal volumes',()=>expect(volume(1000000)).toBe('1.00 MB'))});
