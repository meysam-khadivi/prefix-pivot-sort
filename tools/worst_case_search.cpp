// Hill-climbing search for inputs where Prefix Pivot Sort needs many comparisons
// (objective 0: comparisons / (n log2 n); 1: comparisons relative to pdqsort).
// Build: g++ -O2 -std=c++17 worst_case_search.cpp -o worst_case_search
// Run:   ./worst_case_search [n=50000] [iterations=4000] [objective=0]
// An input = list of segments; each segment: kind, length weight, value base, value scale.
#include "../cpp/prefix_pivot_sort.hpp"
#include "../benchmark/cpp/pdqsort.h"
#include <cstdio>
#include <cmath>
#include <vector>
#include <random>
#include <algorithm>
#include <string>
static long long ncmp;
struct Cnt{ bool operator()(int a,int b)const{ ncmp++; return a<b; } };
struct Seg{ int kind; double w; double base; double scale; int period; };
std::mt19937_64 R(12345);
double U(){ return (R()>>11)*(1.0/9007199254740992.0); }
Seg rseg(){ return Seg{(int)(R()%8), 0.05+U(), U(), U()*U(), 1+(int)(R()%64)}; }
std::vector<int> build(const std::vector<Seg>&s,long n){
  double tw=0; for(auto&x:s)tw+=x.w; std::vector<int> a; a.reserve(n);
  std::mt19937 r(7);
  for(size_t k=0;k<s.size();k++){ long len = k+1==s.size()? n-(long)a.size() : (long)(n*s[k].w/tw);
    if(len<0)len=0; if((long)a.size()+len>n) len=n-a.size();
    double b=s[k].base*n, sc=s[k].scale*n+1;
    for(long i=0;i<len;i++){ double x;
      switch(s[k].kind){
        case 0: x=b+sc*i/len; break;                       // ascending
        case 1: x=b+sc*(len-i)/len; break;                 // descending
        case 2: x=b+sc*((r()%100000)/100000.0); break;     // random
        case 3: x=b; break;                                // constant
        case 4: x=b+sc*((i%s[k].period)/(double)s[k].period); break;  // sawtooth
        case 5: x=b+sc*(i<len/2? 2.0*i/len : 2.0*(len-i)/len); break;  // organ pipe
        case 6: x=b+sc*((i%2)? 1.0*i/len : 1.0-1.0*i/len); break;     // interleaved up/down
        default: x=b+ (long)(sc*i/len) % (s[k].period+1); break;     // few distinct, stepped
      }
      a.push_back((int)x); } }
  return a; }
long long comps(std::vector<int> a,int which){ ncmp=0;
  if(which==0) prefix_pivot::sort(a.begin(),a.end(),Cnt()); else pdqsort(a.begin(),a.end(),Cnt());
  return ncmp; }
int main(int argc,char**argv){
  long n=argc>1?atol(argv[1]):50000; int iters=argc>2?atoi(argv[2]):4000; int objective=argc>3?atoi(argv[3]):0;
  double nl=n*std::log2((double)n);
  double globalBest=0; std::vector<Seg> gbs;
  for(int restart=0;restart<8;restart++){
    std::vector<Seg> cur; int ns=1+R()%6; for(int i=0;i<ns;i++)cur.push_back(rseg());
    auto score=[&](const std::vector<Seg>&s){ auto a=build(s,n); double c=comps(a,0);
      return objective==0 ? c/nl : c/(double)comps(a,1); };
    double best=score(cur);
    for(int it=0;it<iters;it++){
      auto cand=cur; int op=R()%5;
      if(op==0 && cand.size()<12) cand.insert(cand.begin()+R()%(cand.size()+1),rseg());
      else if(op==1 && cand.size()>1) cand.erase(cand.begin()+R()%cand.size());
      else { auto&g=cand[R()%cand.size()]; switch(R()%5){ case 0:g.kind=R()%8;break; case 1:g.w=0.01+U();break;
             case 2:g.base=U();break; case 3:g.scale=U()*U();break; default:g.period=1+R()%256; } }
      double sc=score(cand); if(sc>=best){best=sc;cur=cand;}
    }
    printf("restart %d: best %.3f  segs:",restart,best);
    for(auto&g:cur)printf(" [k%d w%.2f b%.2f s%.3f p%d]",g.kind,g.w,g.base,g.scale,g.period); printf("\n");
    if(best>globalBest){globalBest=best;gbs=cur;}
  }
  // verify the worst one at larger sizes
  printf("worst: %.3f; scaling of comparisons/(n log2 n) for Prefix Pivot Sort / pdqsort:\n",globalBest);
  for(long m:{n/10,n,n*10,n*100}){ auto a=build(gbs,m); double l=m*std::log2((double)m);
    printf("  n=%ld  pps %.3f  pdq %.3f\n",m,comps(a,0)/l,comps(a,1)/l); }
}
